---
type: Guide
title: Release process
description: Release checks, supported targets, publication, and recovery.
generated: { by: openai-codex/gpt-6.2-sol, at: 2026-11-29T07:54:00Z }
---

# Release process

## Release proposal

Prepare a reviewed PR with matching Cargo.toml and Cargo.lock versions, a dated
changelog section, and any migration, compatibility, or support changes.
Use the package version and a `v<version>` tag, including prerelease suffixes.
Do not publish from `Unreleased`.

After merge, tag the reviewed main-branch commit and dispatch
[release.yml](../.github/workflows/release.yml). It checks tag, version, and
changelog agreement; runs preflight and native tests; builds with the pinned
compiler and lockfile; smoke-tests packages; and creates a draft from the changelog.

## Platform and artifact contract

| Target | Native build and test host | Support floor |
| --- | --- | --- |
| aarch64-apple-darwin | macOS 15 arm64 | macOS 14 |
| x86_64-unknown-linux-gnu | Ubuntu 24.04 x86_64 | Ubuntu 24.04, glibc 2.39 |
| aarch64-unknown-linux-gnu | Ubuntu 24.04 arm64 | Ubuntu 24.04, glibc 2.39 |

Every target must pass native build and test checks. WSL follows the Linux
requirements. Windows, Intel macOS, and musl are not release targets. Add targets
only with tested demand; a Rust triple alone does not establish Linux ABI support.

Archives are named `tview-v<semver>-<rust-target-triple>.tar.gz` and contain
`tview`, `LICENSE.txt`, and `BUILD-INFO.txt` at the root. Packaging copies the
upstream [MIT license](../LICENCE.md) byte for byte to `LICENSE.txt`, the name
required by the Homebrew formula. Build metadata records
tag, commit, compiler, target, host OS, support floor, and features.
Default features are `saved-views,sqlite,clipboard`; Elasticsearch is source-build
opt-in with separate preflight coverage. Each `.sha256` file contains the archive
hash and basename. Packaging extracts each archive and checks the executable,
version, and offline stdin-to-table output. Checksums do not identify a signer.

## Publish and recover

The workflow creates a draft with all three archives and checksums. It refuses
existing releases and never overwrites assets. A maintainer reviews every target
and the notes before publication. Mark versions with prerelease suffixes as prereleases.

Crates.io is the primary channel. Publish from the same reviewed tag as the
archives, after all checks pass. Preflight runs the package dry run below.
An authorized maintainer publishes with:

```bash
source scripts/tools-versions.sh
bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo publish --locked
```

For the first release, check the published installation:

```bash
cargo install tview --version 0.1.0 --locked --root /tmp/tview-release-check
```

Run its version and offline stdin smoke checks. Also verify `cargo install tview`,
then publish the GitHub draft. Keep credentials in Cargo's credential store or
CI secrets, never in the repository.

If draft creation or upload partly fails, compare existing checksums and upload
only missing verified files. Never use `--clobber`. If rebuilt bytes differ,
retain existing assets and release a new version. Never move a published tag or
republish different source under the same version. A GitHub failure does not
justify removing a published crate; repair missing assets from the reviewed source.
Any future Homebrew updater must verify hashes and layout, open a formula PR,
and pass supported-host installation tests before merge.

## Local release checks

### Preflight

On the reviewed tag, use the same checks as the release `preflight` job.
Set `TAG` to that tag from the clean checkout and use the
[pinned prerequisites](contributing.md#local-preflight-and-ci).

```bash
candidate=$(mktemp -d)
source scripts/tools-versions.sh
git merge-base --is-ancestor HEAD origin/main
bash scripts/release-check.sh "$TAG" > "$candidate/release-notes.md"
bash scripts/preflight.sh
bash scripts/preflight.sh msrv
bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo publish --locked --dry-run
```

### Build and verify a candidate

Use a clean checkout at the same commit on Sideswipe macOS arm64, Ironhide
Ubuntu 24.04 x86-64, and Ubuntu 24.04 arm64 in Sideswipe's ARM VM. Set `TARGET`
to the matching triple from the platform table. Use a fresh output directory
on each host. The shared packaging script also works on an untagged candidate
branch for validation. Keep those archives local even when filenames match an
existing release. macOS packaging defaults to keeping symbols to avoid a
[loader error in stripped proc-macro libraries](https://github.com/rust-lang/rust/issues/157750).
The macOS 14 deployment target still applies.

```bash
candidate=$(mktemp -d)
source scripts/tools-versions.sh
bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo test --locked --quiet
bash scripts/release-package.sh "$TARGET" "$candidate/dist"
(cd "$candidate/dist" && shasum -a 256 -c ./*.sha256)
```

To check the install layout needed by Homebrew, extract the archive into a
fresh directory. Compare `LICENSE.txt` with `LICENCE.md`, inspect the commit in
`BUILD-INFO.txt`, and run `tview --version` and an offline smoke test using the
extracted binary. For a Homebrew update, use a disposable Homebrew environment
and a local copy of the tap formula with the candidate URL and hash. Run
`brew install` and `brew test tview` on the supported hosts. A newer macOS host
does not test the macOS 14 floor.

For a local crate install check from an untagged candidate, use this sequence
from the checkout with `VERSION` set to the manifest version.

```bash
bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo package --locked --target-dir "$candidate/crate"
mkdir "$candidate/src"
tar -xzf "$candidate/crate/package/tview-$VERSION.crate" -C "$candidate/src"
bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo install --locked \
  --path "$candidate/src/tview-$VERSION" --root "$candidate/install"
"$candidate/install/bin/tview" --version
printf 'Name,Count\nalpha,2\n' | "$candidate/install/bin/tview" --no-view --output table -
```

### Bundle verification

Collect the three archives and sidecars from the same candidate revision in
one staging directory, with release notes for a tagged build. In that directory,
set `TAG` to the archive version (for example, `v0.1.1`) and run:

```bash
for target in aarch64-apple-darwin x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu; do
  archive="tview-$TAG-$target.tar.gz"
  test -f "$archive" && shasum -a 256 -c "$archive.sha256" || exit 1
done
```

This covers the archive check in `draft`. GitHub runs artifact transfer,
existing-release detection, draft creation, and attachment upload. Crates.io
publication and installation from the registry are release steps.
