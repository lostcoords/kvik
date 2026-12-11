# Changelog

Each release has one section. The release job publishes the section of each tag as its release notes.

To release X.Y.Z: rename `## Unreleased` to `## X.Y.Z`, set `version = "X.Y.Z"` in `Cargo.toml`, commit, and push the
tag `vX.Y.Z`. After the release, set the next `X.Y.Z-dev` version and add a new `## Unreleased` section.

## Unreleased

### Features

- `kvik compile --target <name>` cross-compiles for `linux-x64`, `linux-arm64`, `darwin-x64`, or `darwin-arm64`: it
  downloads the kvik of the same release for that platform, checks it against `SHA256SUMS`, and keeps it in the cache.
- `kvik compile --target-binary <path>` writes the program onto a kvik binary of another platform, such as the macOS
  arm64 kvik on a Linux host. The binary must have the engine stamp of the running kvik.
- `kvik compile` signs macOS arm64 output itself, without `codesign`, so any host can make it.

### Fixes

- The Linux binaries need glibc 2.28 or newer: Debian 10, RHEL 8, Ubuntu 20.04, Amazon Linux 2023, or later. A
  program that `kvik compile` writes for Linux has the same floor.
