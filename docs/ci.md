# Local checks and manual releases

GitHub Actions is disabled for this repository, and no workflow files are kept
under `.github/workflows`. Pushes, pull requests and tags do not run hosted checks
or publish releases. Checks and releases are manual until this policy changes.

## Linux checks

From an x86_64 Linux checkout, run:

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

The command stops on any failure and runs the former Linux CI steps:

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
   (nothing may need newer than GLIBC 2.36) in the bundle audit.
8. Only from a clean tree: a versioned AppImage zip, its corresponding native
   source archive and a `COMMIT` file with the commit they were built from, in
   `target/dist/<version>/<arch>/`. With uncommitted changes the checks still
   run, but no release assets are written.

Only x86_64 Linux is checked and released for now. ARM checks and new ARM release
packages are paused. The lower-level AppImage build scripts retain ARM support
for later use. Failed UI screenshots and logs remain in `target/e2e-failures/`.

The native runtime and its source archive remain the same as the AppImage build
documented in [media runtime](media-runtime.md). The test executables find that
runtime through the RUNPATH `build.rs` sets; no library path is set in the
checks container, on the host or by the shipped AppImage.

## Manual release

1. Bump the package version in `Cargo.toml` and its own entry in `Cargo.lock`,
   merge the change into `main`, and check out that exact clean commit on the
   x86_64 Linux build machine.
2. Run `scripts/check-linux.sh`. Use the two files in
   `target/dist/<version>/x86_64/`, and check that its `COMMIT` matches
   `git rev-parse HEAD`. Do not reuse
   packages from an older commit or from a failed check run.
3. Complete the applicable [hardware release checklist](release-checklist.md)
   with those packages and record any checks that remain unverified.
4. Create and push an annotated version tag. This does not trigger a build or
   release:

   ```sh
   version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
   [[ $(cat "target/dist/$version/x86_64/COMMIT") == $(git rev-parse HEAD) ]] || { echo "assets are from another commit"; exit 1; }
   git tag -a "v$version" -m "Filepad v$version"
   git push --atomic origin main "v$version"
   ```

5. With GitHub CLI authenticated, create a draft with the checked files:

   ```sh
   gh release create "v$version" --verify-tag --draft \
     --title "Filepad v$version" --generate-notes \
     "target/dist/$version/x86_64/Filepad-$version-x86_64.zip" \
     "target/dist/$version/x86_64/Filepad-media-sources-x86_64.tar.xz"
   ```

   State that this release provides x86_64 Linux packages only. Do not attach an
   ARM package from an older release. Add the licence note, which is what tells
   people downloading the AppImage where its sources are:

   ```text
   Filepad is licensed GPL-3.0-or-later. Its source is this release's tag
   (GitHub's "Source code" archives, with Cargo.lock pinning every Rust crate).
   The AppImage bundles LGPL-2.1-or-later builds of mpv, FFmpeg and libplacebo
   with their Debian dependencies; their exact sources and build instructions
   are in Filepad-media-sources-x86_64.tar.xz, and their notices are inside the
   AppImage in usr/share/doc/filepad-media/.
   ```

6. Review the draft's notes and asset names, then publish it:

   ```sh
   gh release edit "v$version" --draft=false --latest
   ```

Every AppImage zip must be accompanied by its matching native source archive.
No local check command creates a tag, pushes commits or publishes a release.
