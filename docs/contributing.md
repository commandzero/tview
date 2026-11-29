---
type: Guide
title: Contributor guide
description: Setup, required checks, and implementation boundaries.
generated: { by: openai-codex/gpt-6.2-sol, at: 2026-11-29T08:10:18Z }
---

# Contributor guide

CommandZero maintains this independently released Rust rewrite of Tabview.
Preserve the upstream [MIT license and attribution](../LICENCE.md). The library
organizes the binary's code and makes no separate API stability promise. Keep
one package unless another consumer or measurements justify a split.

## Standards adoption

Follow the applicable Rust CLI and TUI repository standards. The local bundle
starts at `~/.agents/memory/repo-man/index.md`, unless the nearest parent
AGENTS.md points elsewhere. Obtain a usable copy before changing policy.
Draft standards do not change product commitments; this guide records adoption.

## Compilers and features

Use rustup and the compiler pinned in [rust-toolchain.toml](../rust-toolchain.toml).
Preflight puts the selected toolchain's binaries first on PATH, including Cargo,
rustc, rustfmt, and Clippy. For other Cargo commands, source
`scripts/tools-versions.sh` and run
`bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo …`. Build and test with the
committed lockfile and `--locked`.

The minimum supported Rust version is 1.90.0. CI tests it separately. Raising
it requires a minor release and changelog entry. Before release, check every
supported target and selected feature, including dependencies.

Default releases include `saved-views`, `sqlite`, and `clipboard`.
`elasticsearch` is opt-in. All features coexist. Preflight tests default,
minimal, and all-feature builds, including doctests, and compiles each source
feature alone. No fixed coverage percentage is required.

## Local preflight and CI

Install Node.js, npm, Go, rustup, ShellCheck, and ripgrep.
The [setup script](../scripts/tools-setup.sh) installs the [pinned tools](../scripts/tools-versions.sh).
Include `~/.cargo/bin` on PATH, where setup can install OKF and Actionlint.
The all-feature tests need Python 3 and the OpenSSL CLI for a local TLS fixture.
Native builds need a C toolchain and the system development libraries for the
enabled features, including OpenSSL headers on Linux for Elasticsearch.

```bash
bash scripts/tools-setup.sh
bash scripts/preflight.sh
bash scripts/preflight.sh msrv
```

Scripts target Bash 3.2. Run these groups locally to reproduce the CI jobs.
Use separate `CARGO_TARGET_DIR` directories if you run feature suites concurrently
in the same checkout, since integration tests launch the built `tview` binary.

| CI job | Local path |
| --- | --- |
| `checks` | Run `bash scripts/preflight.sh` with each of `docs`, `scripts`, and `specs`. For PRs, set `PR_TITLE` and multiline `PR_BODY` to the planned metadata and run `bash scripts/preflight.sh pr origin/main HEAD`. |
| `rust` | `bash scripts/preflight.sh rust` runs formatting, Clippy, and the locked feature matrix. Ubuntu 24.04 x86-64 on Ironhide matches the hosted platform. |
| `msrv` | `bash scripts/preflight.sh msrv` runs the locked all-feature and minimal suites with the pinned minimum compiler. |
| `platform` | Run `bash scripts/preflight.sh platform` on Sideswipe macOS arm64 and in Ubuntu 24.04 arm64 in its ARM VM. A newer macOS host does not verify macOS 15 runner behavior. |
| `elasticsearch` | Run `bash scripts/preflight.sh elasticsearch` with local Docker, or set `TVIEW_CONTAINER_ENGINE=podman` for local Podman on Ironhide or Sideswipe. See the [disposable fixture](../tests/fixtures/elasticsearch/readme.md). |
| `Compliance` | Require `checks` to pass and all four code jobs when `bash scripts/preflight.sh scope BASE HEAD` reports `true`. GitHub reports the aggregate under the required `Compliance` context. |

PRs and pushes to `main` with only documentation, OpenSpec files, Dependabot
configuration, or the PR template run the checks job and skip the code jobs.
PR title and OpenSpec association validation still runs on every selected PR
event. Workflow, ruleset, and validator changes run all jobs. Manual runs and
pushes without a usable base run all jobs as well. CI cancels superseded runs
and caches Cargo.

Use Conventional Commits for PR titles and squash commits. Prefer squash merge
and preserve historical commits. The required `Compliance` check covers docs,
scripts, OpenSpec associations, and applicable code checks. The live GitHub
ruleset is managed separately from [its repository record](../.github/main-ruleset.json).
Verify after rollout that a metadata-only PR reports `Compliance` with code
jobs skipped, and that workflow or validator edits report it with all code jobs
required. Maintainers review compatibility and policy changes.

## OpenSpec completion

Contributors declare `OpenSpec changes: none` or a comma-separated list of
change IDs in the PR body, including implementation associations without changed
spec files. Dependabot uses `build(deps):` titles. When GitHub identifies
Dependabot as the PR author, CI treats an omitted declaration as `none`.
The gate still selects changed active and archive paths for every PR, including
renames and deletions. Review the declaration and run:

```bash
bash scripts/openspec-gate.sh origin/main HEAD add-elasticsearch-source
```

The gate compares committed HEAD to its merge base. Before merging, archive each
associated change with completed tasks using
`OPENSPEC_TELEMETRY=0 openspec archive <change-id> --yes`.
The gate uses native `validate --archived` and `validate --specs --strict`.
It never syncs or archives files, and unrelated active work does not block a PR.

Review main requirements against the deltas, especially after `--skip-specs`.
Archive validation alone does not prove synchronization. Changes without deltas
need a reviewed `no-spec-deltas.md`. Preserve historical archives when later
changes update the same requirement.

## Source, binding, and output boundaries

- Commit source configuration only after loading and rebuilding succeed. Saves
  and reloads use that configuration, not pending requests. Reload supersedes
  pending work and preserves compatible state by source identity without
  rediscovering YAML. Latest activation failure must block final export.
- Use one validated saved-view snapshot per invocation. Apply CLI source
  precedence before opening, then bind column metadata before sorts and filters,
  including late columns. Distinguish missing or ambiguous references from
  unavailable numeric profiles. Deliver each warning once, never on stdout.
- Prepare output selection, late binding, accepted field presence, and remainder
  evidence before freezing a complete or prefix projection. Writers only
  serialize it; they must not fetch rows or mutate viewer settings, stores, or
  screen state. Sorting, numeric filters, and full schema scans can require full
  traversal. Local filters must not refill native source limits.
- Retain shared-store schema deltas after preparation failures and replay them
  on normal viewer progress. Do not publish partial output or alter frozen presentation.
- Resolve conditional-color strings consistently for the TUI and colored tables.
  Preserve aliases and rule order. Keep complete-result and preview profiles
  separate; plain table, JSON, and JSONL must not profile solely for color.
  Record color-work measurements in the active change. Never claim unmeasured speedups.

See [saved views](saved-views.md), [CLI output](cli-contract.md),
[large files](large-files.md), and [themes](themes.md) for user-facing behavior.

## Unsafe code boundary

Rust denies unsafe code except for:

1. Windows terminal handles in [terminal.rs](../src/ui/terminal.rs). Close owned
   duplicates once, keep borrowed process handles open, and restore handles on failure.
2. Unix PTY setup and signals in [interactive_output.rs](../tests/interactive_output.rs),
   confined to tests.

Changes in either scope require ownership and safety review plus native tests.
Reject unsafe code elsewhere. Windows release support requires a separate decision.

## Documentation bundle

`docs/` is a flat OKF 0.2 bundle with an index. Keep OpenSpec files in `openspec/`
and tools, schemas, and temporary reports outside `docs/`.
Run `bash scripts/preflight.sh docs` to validate the complete bundle, local links,
and index coverage. No additional frontmatter schema is required.
Preserve imported text and attribution, link source artifacts, and record each
edit's author and time. Record only checks that ran; do not autofix in CI.
