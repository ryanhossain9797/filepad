# Checks and releases

GitHub Actions runs `scripts/check-linux.sh` on x86_64 and aarch64 runners for
every pull request and every push to `main` (`.github/workflows/ci.yml`), and
builds and attaches both architectures' AppImages to a draft release for every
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
   (nothing may need newer than GLIBC 2.36) in the bundle audit.
8. Only from a clean tree: the AppImage, its corresponding native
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
   version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
   git tag -a "v$version" -m "Filepad v$version"
   git push origin "v$version"
   ```

4. The Release workflow checks that the tag matches the version, runs
   `scripts/check-linux.sh` on both architectures from the tagged commit, and
   creates a draft release with `Filepad-<arch>.AppImage` and
   `Filepad-media-sources-<arch>.tar.xz` for each, the licence note (which tells
   people downloading an AppImage where its sources are) and generated notes.
5. Add the highlights to the draft's notes, then publish it:

   ```sh
   gh release edit "v$version" --draft=false --latest
   ```

Every AppImage must be accompanied by its matching native source archive. The
assets only come from a clean checkout of the tagged commit, checked against
the `COMMIT` file the script writes.
