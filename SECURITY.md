# Security

## Reporting a problem

Please report security problems privately through GitHub: [Report a vulnerability](https://github.com/ryanhossain9797/filepad/security/advisories/new). Don't open a public issue for them.

Only the latest release gets fixes. A fix ships within a week, and a critical one that affects Filepad as released ships as soon as it's ready.

## What Filepad touches

**Files**
- The folders you browse. Filepad only changes files when you ask it to: copy, move, rename, delete, Trash, extract, compress, save in the editor, make executable.
- Its settings: `~/.config/filepad/settings.toml`.
- Its log: `~/.local/state/filepad/filepad.log`, with the previous run's as `filepad.old.log`, each at most 1 MiB. It records what Filepad did (controllers seen, displays and zoom, drives mounted and removed, the kind and outcome of file operations, the update check and updater steps, the player's decoder and commands, sleep inhibition, panics). It never holds the names or contents of the files and folders you work with; the only path in it is Filepad's own AppImage, with your home folder written as `~`. Nothing sends it anywhere: you attach it to a report yourself (Settings › Diagnostics › Log shows where it is).
- Thumbnails: `~/.cache/thumbnails`, the cache Linux desktops share. Filepad's thumbnails are private to you (`0600`).
- The Trash: `~/.local/share/Trash` and the `.Trash-<uid>` folders on drives.
- `/tmp/addnonsteamgamefile`, an empty file Steam requires, only when you choose Add to Steam.
- Its own AppImage, only when you choose Update in Updates: the new version is downloaded beside it as `<name>.filepad-part`, then renamed over it.

**System services** (D-Bus)
- UDisks2, on the system bus: lists removable drives, and mounts, unmounts, locks and powers them off when you ask. Your system's polkit rules decide what's allowed.
- The desktop portal's Inhibit and `org.freedesktop.ScreenSaver`: keep the screen on while a video plays. The portal also keeps the device awake during a file operation.

**Devices and system information**
- `/dev/input/event*`: reads game controllers.
- The GPU (OpenGL, VAAPI) and audio (PulseAudio, which PipeWire also provides, or ALSA), through the system's drivers.
- `/sys/class/drm`: the connected monitors' names and sizes (EDID), to remember zoom per display.
- `/proc/<pid>/cwd` and `/proc/<pid>/stat`, only for the terminal's own shell, to keep it in the same folder as the browser.
- X11 settings (`XSETTINGS`, `Xft.dpi`), for the screen scale.
- Whether Steam is installed: `steam` (or `flatpak`) in `/usr/bin`, `/usr/games`, `/usr/local/bin`, `/bin`, or the Snap folders `/snap/bin` and `/var/lib/snapd/snap/bin`, and its Flatpak in `/var/lib/flatpak/app` or `~/.local/share/flatpak/app`.
- `/etc/passwd` and `/proc/self`, only to find your login shell when you open the terminal.

**Programs it starts**
- Your login shell (from `/etc/passwd`, else bash, else sh), only when you open the terminal.
- `steam`, or `flatpak run com.valvesoftware.Steam`, only when you choose Add to Steam.
- A program you choose Run on (an AppImage or another program with the execute bit), started as itself in its own folder with Steam's overlay preload removed, and then left alone. The first time, Filepad asks first. A script (a `#!` file, or one named `.sh` or `.bash`) is instead typed into the built-in terminal's shell as its quoted path, so it runs there with its output visible.
- A downloaded Filepad update, only when you choose Update: once with `--self-check` to make sure it starts, and again when you choose Restart.

**Environment variables it reads:** none that configure Filepad; its settings are all in Settings. It only reads what the system or Steam uses to tell it something: `LD_PRELOAD` (to keep Steam's overlay out of the shell), Steam's `SDL_GAMECONTROLLER_*` controller lists, `APPIMAGE` (the file to replace when updating), and `WAYLAND_DISPLAY`, `DISPLAY` and `GAMESCOPE_WAYLAND_DISPLAY` (which display server to use, and whether the X11 scale check applies: launched by Steam with Steam Input on a desktop, it uses X11, since Steam can't see a Wayland window's focus there).

**Clipboard:** only when you press Copy, Cut or Paste on the on-screen keyboard, or use the keyboard shortcuts in a text field.

**Network:** one request at each start, to see whether a newer release is out: `GET https://api.github.com/repos/ryanhossain9797/filepad/releases/latest`, over HTTPS checked against bundled root certificates. It sends nothing about you beyond what any web request does (your IP address, and `User-Agent: Filepad`), reads only the release's version number, its files' addresses and the highlights in its notes, and downloads nothing by itself. When you choose Update, it downloads that release's `SHA256SUMS`, `SHA256SUMS.minisig` and AppImage from GitHub over HTTPS. Nothing else in Filepad opens a network connection, and its bundled FFmpeg is built without network support. Every end-to-end test fails if any process opens an internet socket other than this request's.

A test (`src/tests.rs`) fails when the code starts a program, uses a D-Bus service, reads an environment variable or names a system path that isn't in this list.

## Untrusted input

Files you download or plug in can be crafted. This is what Filepad reads from them and what guards each one.

| Input | Guarded by | Not guarded |
|---|---|---|
| **Archives** (zip, 7z, RAR, tar, compressed files) | Pure-Rust decoders. Unpacked into a fresh folder first, then moved into place. Paths that leave the folder (`..`, absolute, drive letters) are skipped. Links and device files are skipped. Permissions are kept without setuid or setgid. Memory limits for LZMA (1.6 GB) and RAR (2 GiB). | Total size: an archive that expands hugely fills the disk until you cancel or the disk is full; then everything it wrote is removed. |
| **Images** | Pure-Rust decoders. Limits of 16384 pixels per side and 512 MiB of memory (JPEG XL: 50 megapixels, 2 GiB). Only regular files are opened. | |
| **SVG** | Read through a 64 MiB limit. Never opens other files it names; embedded images get the image limits. | |
| **Video and audio** | FFmpeg and mpv (C), LGPL builds with no network support. mpv never follows playlists, edit lists or references inside a file. The weekly security check opens an issue for each new FFmpeg point release and Debian update. | FFmpeg's decoders run inside Filepad's process, without a sandbox. |
| **File names** | Never passed to a shell to run. The terminal's `cd` is quoted, and a name with control characters isn't typed at all. Add to Steam percent-encodes the path. mpv gets the path as bytes. | |
| **GitHub's reply** (the update check) | Read through a 1 MiB limit, HTTPS only. Only a tag made of three numbers (`v0.1.55`) is used; anything else counts as a failed check. The only other text shown is the release notes' highlights in the Updater: the bullets under "## Highlights", at most 8, each cut to 400 characters, drawn as plain text with no links or markup. | |
| **A downloaded update** | `SHA256SUMS` must carry a minisign signature from the release key built into Filepad (`packaging/minisign.pub`) whose trusted comment names that release, so an older signed list can't pass for a newer one. The AppImage must match its signed SHA-256, be at most 512 MiB, be an AppImage, and answer `--self-check` with the expected version within a minute; until all of that holds it stays a separate `.filepad-part` file, and only then is it renamed over the running AppImage, so a failure leaves the old one untouched. | Whoever holds the release signing key can publish an update Filepad accepts. |
| **Monitor EDID** | Pure-Rust parser with bounds checks. | |
| **A folder that keeps changing** | Changes are collected for 250 ms before reloading. | |
| **Pasting into the terminal** | When the program asks for bracketed paste, escape characters are removed so the paste can't end early. | Without bracketed paste, a pasted newline runs the line, as in any terminal. |
| **The shared thumbnail cache** | A cached thumbnail is used only if it's a PNG of at most 128 px a side, read through a 4 MiB limit; anything else is made again from the file. Before 0.2.0 one written by another app was decoded at whatever size it had. | |

## Checks on every change

- `cargo deny`: known vulnerabilities in Rust crates, licences, and where crates come from.
- Clippy with the pedantic lints, unit and whole-app tests, and end-to-end tests of the real AppImage with the network check above.
- A bundle audit: no GPL code, no encoders, no network protocols in the media libraries.
- Every source download is checked against a fixed checksum, and every GitHub Action is pinned to a commit.
- Each release has an SBOM (`Filepad-sbom-<arch>.cdx.json`) for scanners such as Grype and Trivy.
- Each release has `SHA256SUMS`, signed with minisign (`SHA256SUMS.minisig`, key in `packaging/minisign.pub`). Check a download with `minisign -Vm SHA256SUMS -p minisign.pub`, then `sha256sum -c --ignore-missing SHA256SUMS`.
- Every Monday, a security check looks for new FFmpeg and Debian fixes and Rust advisories, and opens an issue for each.
