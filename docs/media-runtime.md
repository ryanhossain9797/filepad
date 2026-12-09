# Media runtime

Filepad uses `rsmpv` 0.2.1 for player handles, typed properties, owned events, callback lifetimes and OpenGL rendering. The renderer co-owns the player and is destroyed with eframe's GL context current. The small `load_file` call through the wrapper's sys API preserves non-UTF-8 Linux paths. All other player operations use the wrapper.

Unlike the earlier handwritten runtime loader, the executable now links libmpv. Local development needs either `scripts/build-mpv.sh <arch>` (Docker) or a system development package (`libmpv-dev` on Debian/Ubuntu). A bare executable without its media runtime will not start. The AppImage includes that runtime.

## Building

Run `scripts/build-appimage.sh x86_64` or `scripts/build-appimage.sh aarch64` on a machine of that architecture. Both use the pinned Rust toolchain's Debian 12 container. The media build is cached in `target/mpv/<arch>` using the hash of the scripts, build definitions, source checksums and Rust toolchain. The old Rust-only cross-build cannot supply architecture-matched native dependencies; use the ARM runner for aarch64.

The source archives in `packaging/mpv/sources.sha256` are downloaded and verified before compilation. FFmpeg comes as its published tarball, and libdisplay-info as Debian's original tarball from the same snapshot as the Debian packages. mpv and libplacebo are fetched from git at the commit their release tag points to (`MPV_COMMIT` and `PLACEBO_COMMIT` in `scripts/lib.sh`) and packed with `git archive` and `gzip -n` in the build image, which gives the same bytes every time; GitHub's generated tag tarballs aren't guaranteed to stay byte-identical. To update either one, set its version and the tag's commit (`git ls-remote <repo> 'refs/tags/v<version>^{}'`), then take the new hash from the build's error, which names the archive and its hash. Moving `BUILD_IMAGE` to a newer image can change git's or gzip's output, so a toolchain bump may need these two hashes refreshed the same way:

| Component | Version | Configuration |
|---|---|---|
| mpv | 0.41.0 | LGPL; library only; no GPL, Lua or JavaScript; OpenGL/EGL, VAAPI/DRM, PulseAudio, ALSA |
| FFmpeg | 7.1.6 | LGPL; no GPL or nonfree; decoding, demuxing, filters and VAAPI; no encoders, muxers, devices, network protocols or executables |
| libplacebo | 7.349.0 | Shared library; no Vulkan, shaderc or glslang |
| libdisplay-info | 0.2.0 | MIT; supports mpv's DRM build |

Debian 12 supplies libass, freetype, harfbuzz, fribidi, fontconfig, dav1d, libva, audio libraries and their dependencies. `debian-sources.lock` pins their source versions and `debian-sources.sha256` verifies their archives; a Debian update requires a deliberate review of those pins. The build image is pinned too, so an old release can be rebuilt as it was: `scripts/lib.sh` sets `BUILD_IMAGE` (the `rust:<toolchain>-bookworm` image by digest, updated with the toolchain) and `DEBIAN_SNAPSHOT`, a snapshot.debian.org timestamp that apt installs and downloads every Debian package and source from. To take a Debian update, set `DEBIAN_SNAPSHOT` to a time after it, rebuild, and update the lock and checksums to what the build reports. The resulting `NOTICE` records exact binary and source versions. The release source archive also contains SHA-256 hashes of every downloaded file, the upstream archives and build scripts. No distribution libmpv or FFmpeg is packaged.

## Layout and dependency checks

- Executable: `usr/bin/filepad`, RUNPATH `$ORIGIN/../lib/filepad`.
- Media libraries and their dependency closure: `usr/lib/filepad`, each with RUNPATH `$ORIGIN`.
- Licence texts, Debian copyright files and version/source notices: `usr/share/doc/filepad-media`. Every Rust crate statically linked into `filepad` (403 today) has its licence files in `licenses/rust/<crate>-<version>/` and a line in `NOTICE`, generated from `Cargo.lock` by `scripts/rust-notices.py`; a crate that ships no licence file gets its declared licence, authors and source with the MIT and Apache-2.0 texts.
- Matching source archives, Debian source patches and build instructions: `Filepad-media-sources-<arch>.tar.xz`, attached to every release alongside the AppImage.
- Component list: `usr/share/doc/filepad/sbom.cdx.json`, also attached to every release as `Filepad-sbom-<arch>.cdx.json`. It's a CycloneDX 1.6 SBOM written by `scripts/sbom.py` from `cargo metadata` (the same crates as the notices, with `Cargo.lock`'s checksums), the toolchain's Rust standard library, and `components.json`, which `stage-mpv.py` writes beside `NOTICE`: each upstream library with its licence, source archive hash, package URL and, for FFmpeg and mpv, its CPE, and each Debian binary package with its source package. The Debian packages hang off a `debian 12` operating-system component, which Trivy needs to match them against Debian's advisories. The executable is built with `cargo auditable` (installed in the build image), which embeds its resolved crate list in a `.dep-v0` section; the build fails if that section is missing. `strip = true` keeps it.

`check-bundle.py` runs `ldd` on every library and the executable. Unresolved dependencies, absolute build RUNPATHs and dependencies outside the bundle fail the build. The allowed host set is glibc and its loader, plus the GL/EGL/GBM/DRM graphics stack. VAAPI drivers remain on the host; libva itself is bundled. An incompatible or missing hardware decoder falls back to software through `hwdec=auto-safe`.

**Audio** goes through PulseAudio, with ALSA as the fallback. mpv is built without its PipeWire output: Debian 12's libpipewire looks for its modules in Debian's folder, so on Arch and Fedora it fails and mpv moves on to PulseAudio (SteamOS is built on Arch and keeps them in the same place), and on Ubuntu 24.04 the host's newer modules don't load into it. It only connected on Debian 12. Desktops that use PipeWire normally run its PulseAudio server too (`pipewire-pulse`, as SteamOS does), and the bundled libpulse played through it on every distro tried: Debian 12, Ubuntu 22.04 (real PulseAudio) and 24.04, Fedora and Arch (checked 2026-12-03 with a probe linked to the bundled libmpv). The bundled ALSA reads plugins from Debian's folder too, so through a sound server it only works on Debian-family hosts; it remains for systems without one.

libplacebo links its C++ runtime statically with hidden symbols. Shipping Debian 12’s shared `libstdc++` prevented newer Mesa drivers from loading (`GLIBCXX_3.4.31` was missing); the audit rejects such a bundle. The host graphics driver can load its own C++ runtime. GCC’s matching source and runtime licence notices are included. It links with `--gc-sections`, so unused C++ runtime code is left out; otherwise `std::random_device` came along and needed glibc 2.36's `arc4random`.

`libxkbcommon-x11` (with `libxkbcommon` and `libxcb-xkb`) is bundled too, though nothing links it: winit loads it with `dlopen` on X11 and panics without it, and minimal systems such as the AppImage catalog's Ubuntu 22.04 test machine don't have it. It isn't on AppImage's exclude list, so it's bundled like any dependency; `stage-mpv.py` names it as an extra root of the dependency walk, as linuxdeploy's `--library` would, and the executable's RUNPATH lets `dlopen` find it. The smoke test starts the AppImage on Wayland and on X11 (Xvfb) in a container without it.

expat is the one Debian library built here rather than copied: Debian 12's build uses glibc 2.36's `arc4random_buf`. `compile-mpv.sh` builds it from the locked Debian source with Debian's patches and flags, minus `arc4random` (it falls back to `getrandom`), and `stage-mpv.py` bundles that build in place of Debian's. Together these keep the bundle at glibc 2.35, so it runs on Ubuntu 22.04.

No launcher changes `LD_LIBRARY_PATH`. The AppImage's `AppRun` points straight at the executable, and the terminal inherits no media library search-path override.

## Validation

`scripts/test-appimage.sh <arch>` builds an AppImage with `dev-tools` enabled for scripted input and screenshots, extracts it, audits it again, and runs all e2e scenarios in a clean Debian container with no libmpv installed and networking disabled, each under `strace`, failing if Filepad opens any internet socket other than the update check's (the `offline` scenario plays crafted files that name servers). The container pins `api.github.com` to `192.0.2.1`, an address that is never routed, so the update check connects to exactly that address without a DNS lookup and fails at once; that one connection is allowed, and the start-up scenario must make it. It covers playback, pause/seek, reopen, the file browser, editor and terminal, including its environment. Failed screenshots and logs are preserved. `scripts/check-linux.sh` runs those checks locally after formatting, dependency checks, clippy and tests, then builds and audits the production AppImage without `dev-tools`. CI runs the same script on x86_64 and aarch64, and version tags build both architectures' releases. See [checks and releases](ci.md).

The silent H.264/AAC fixture verifies decoding and visible frames; it cannot verify audible output or SteamOS driver compatibility. The real Deck codec/audio and CPU-fallback checks remain in `release-checklist.md`. Filepad writes `hwdec-current` to its log (`~/.local/state/filepad/filepad.log`) whenever video is configured.

## Measured size

The x86_64 production AppImage built on 2026-10-30 is **21.67 MiB** (22,718,968 bytes), with 54 bundled libraries. The earlier Rust-only AppImage was about 5 MiB. The corresponding-source archive is about 196 MiB, mostly Debian source packages, and is a separate release download. The aarch64 production AppImage reports about **21 MiB** in its successful native CI build.
