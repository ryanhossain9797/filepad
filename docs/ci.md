# Checks and releases

GitHub Actions runs `scripts/check-linux.sh` on x86_64 and aarch64 runners for
every pull request and every push to `main` (`.github/workflows/ci.yml`), and
builds and publishes a release with both architectures' AppImages for every
version tag (`.github/workflows/release.yml`). The same script runs locally.

## Linux checks

From an x86_64 or aarch64 Linux checkout, run:

```sh
scripts/check-linux.sh
```

The host needs Bash, Python 3.11 or newer, Docker with access to its daemon, and
an internet connection for the first build and dependency advisory updates. Rust,
clippy, rustfmt, uncomment 3.10.3 and cargo-deny 0.20.2 run inside the pinned Rust
toolchain's Debian 12 container. Native libraries, Docker layers and Cargo caches
stay under Docker and `target/` for subsequent runs.

Local Docker builds omit default provenance attestations so cached base-image
identities stay stable between runs. The check container adds a passwd entry for
the host user ID so terminal and D-Bus tests can run as that unprivileged user.

The command stops on any failure and runs, for the machine's architecture:

1. Formatting and comment checks.
2. Dependency security, license, source and version checks with `deny.toml`.
3. Clippy with the default features and all features, both with warnings denied,
   for Linux and again for `x86_64-pc-windows-gnu`. The Windows pass only
   type-checks and lints (nothing is built or shipped for Windows); it keeps
   Linux-only code behind `src/platform/` (ADR-020).
4. All-feature unit and integration tests, including the UDisks2 client against
   a fake UDisks2 service on a private D-Bus.
5. All packaged UI acceptance scenarios under headless Weston with software GL,
   in the existing network-disabled container without host libmpv.
6. A production AppImage build without dev-tools and the native bundle audit.
7. A smoke start of the production AppImage (it must still be running after
   8 seconds under headless Weston, with no panic) and a glibc floor check
   (nothing may need newer than GLIBC 2.35) in the bundle audit.
8. Only from a clean tree: the AppImage, its `.zsync` file, its corresponding native
   source archive and a `COMMIT` file with the commit they were built from, in
   `target/dist/<version>/<arch>/`. With uncommitted changes the checks still
   run, but no release assets are written.

Failed UI screenshots and logs remain in `target/e2e-failures/`.

The native runtime and its source archive remain the same as the AppImage build
documented in [media runtime](media-runtime.md). The test executables find that
runtime through the RUNPATH `build.rs` sets; no library path is set in the
checks container, on the host or by the shipped AppImage.

## Release

1. Bump the package version in `Cargo.toml` and its own entry in `Cargo.lock`,
   and merge the change into `main`.
2. Complete the applicable [hardware release checklist](release-checklist.md)
   and record any checks that remain unverified.
3. Tag that commit and push the tag:

   ```sh
   version=$(source scripts/lib.sh && version)
   git tag -a "v$version" -m "Filepad v$version"
   git push origin "v$version"
   ```

4. The Release workflow checks that the tag matches the version, runs
   `scripts/check-linux.sh` on both architectures from the tagged commit, and
   publishes a release with `Filepad-<arch>.AppImage`, its `.zsync` file (for
   updaters),
   `Filepad-media-sources-<arch>.tar.xz` and `Filepad-sbom-<arch>.cdx.json` for each, `Filepad-steam-artwork.zip` (the Steam shortcut artwork from `packaging/steam/`, once per release), the licence note (which tells
   people downloading an AppImage where its sources are) and generated notes.
   Before publishing, `scripts/sign-release.sh` writes `SHA256SUMS` (every
   asset's SHA-256) and signs it with minisign 0.12 (pinned in
   `packaging/minisign.sha256`) using the `MINISIGN_SECRET_KEY` secret, with
   the trusted comment `Filepad v<version>`. It then checks the signature
   against `packaging/minisign.pub`, the public key Filepad's updater trusts,
   and stops the release if it doesn't match.
5. Add the highlights to the release notes:

   ```sh
   gh release edit "v$version" --notes-file notes.md
   ```

Every AppImage must be accompanied by its matching native source archive. The
assets only come from a clean checkout of the tagged commit, checked against
the `COMMIT` file the script writes.

## Weekly security check

`.github/workflows/security.yml` runs `scripts/security-check.sh` every Monday
(and from the Actions tab on demand). It asks three precise questions rather
than running a general scanner, whose matches against FFmpeg's NVD version
ranges are mostly noise (about 200 for a current 7.1 point release):

- **FFmpeg:** is there a newer point release of the branch we ship? Point
  releases carry that branch's security fixes.
- **Debian:** does Debian 12 have a newer source version of anything in
  `packaging/mpv/debian-sources.lock`? The build installs Debian packages from
  a fixed snapshot, so it doesn't pick up updates by itself; this is what
  tells us to move the snapshot forward.
- **Rust crates:** does `cargo deny check advisories` fail on `main` with
  today's advisory database? PRs run it too, but advisories also appear
  between PRs.

Each finding opens a `security-check` issue assigned to the repository owner,
updated while it's still reported and closed once a run no longer reports it.
A run with any finding fails after updating the issues, so GitHub also emails
about the failed run (a run that can't check fails too). The run's summary
also lists the newest release of FFmpeg, mpv, libplacebo and libdisplay-info
beside the shipped versions, for review.

When an issue opens, the fix is released within a week: for Debian, move
`DEBIAN_SNAPSHOT` and update the lock file; for FFmpeg, update its version in
`scripts/lib.sh` after checking the tarball's signature; for a crate, update
it. Then follow the release steps above. A vulnerability that
affects Filepad as shipped and is critical is released as soon as it's fixed.
A scanner such as Grype can still read a release's SBOM for manual triage
(`grype sbom:Filepad-sbom-x86_64.cdx.json`).

## Weekly start on other distros

`.github/workflows/distros.yml` runs every Monday (and on demand). It downloads
the latest release's AppImage and starts it with `scripts/distro-smoke.sh` on
Ubuntu 22.04 and 24.04, Debian 13, the latest Fedora and, on x86_64, the latest
Arch, each with its own Weston, Xvfb, Mesa and a font, as a desktop would have.
It must keep running for eight seconds on Wayland and on X11 without a panic.
The bundled Debian 12 libraries load before the host's own, so this is what
notices a newer distro (a newer Mesa, say) that they no longer work with. Run
it locally with `scripts/distro-smoke.sh <AppImage> <image>`.

## Steam artwork

The Steam shortcut artwork lives in `packaging/steam/`. `build.sh` there is its source: it writes the designs as SVG, turns their text into outlines with `usvg` (so the committed SVGs render the same without the Ubuntu font) and renders the PNGs with `resvg`; it needs `usvg` and `resvg` 0.50.0 and the Ubuntu font, and running it again gives identical files. After changing the design, run it and commit the SVGs and PNGs it writes; the icon is rendered from `packaging/filepad.svg`. The Release workflow zips the committed PNGs as `Filepad-steam-artwork.zip`.
