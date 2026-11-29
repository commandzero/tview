#!/usr/bin/env bash
set -euo pipefail
repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_root"
# shellcheck source=scripts/tools-versions.sh
source scripts/tools-versions.sh
mode=${1:-all}
rust() { bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo "$@"; }
docs() {
  test "$(okf --version)" = "okf $OKF_VERSION (OKF spec v0.2)" || { echo "Install okf $OKF_VERSION" >&2; exit 1; }
  okf validate docs/
  bash scripts/docs-links-check.sh
  # All authored concepts must be discoverable from the bundle-root index.
  for file in docs/*.md; do
    case "$file" in docs/index.md|docs/log.md) continue ;; esac
    rg -Fq "($(basename "$file"))" docs/index.md || { echo "Unindexed concept: $file" >&2; exit 1; }
  done
}
shell_checks() {
  shellcheck scripts/*.sh examples/*.sh tests/fixtures/elasticsearch/*.sh
  bash scripts/checks-test.sh
  actionlint .github/workflows/*.yml
}
specs() {
  test "$(OPENSPEC_TELEMETRY=0 openspec --version)" = "$OPENSPEC_VERSION" || { echo "Install OpenSpec $OPENSPEC_VERSION" >&2; exit 1; }
  OPENSPEC_TELEMETRY=0 openspec validate --specs --strict --no-interactive
}
rust_checks() {
  rust fmt --all --check
  rust clippy --locked --all-targets --all-features -- -D warnings
  rust test --locked --quiet
  rust test --locked --no-default-features --quiet
  rust test --locked --all-features --quiet
  for feature in saved-views sqlite elasticsearch; do
    rust clippy --locked --no-default-features --features "$feature" --all-targets --quiet -- -D warnings
  done
}
pr_contract() {
  local pattern='^(feat|fix|docs|refactor|perf|test|build|ci|chore|revert)(\([^)]+\))?!?: .+'
  local declaration ids
  [[ "${PR_TITLE:-}" =~ $pattern ]] || { echo 'Use a Conventional Commit PR title' >&2; return 1; }
  declaration=$(printf '%s\n' "${PR_BODY:-}" | tr -d '\r' | sed -n '/^OpenSpec changes:/p')
  if [ -z "$declaration" ] && [ "${PR_AUTHOR:-}" = 'dependabot[bot]' ]; then
    ids=none
  else
    ids=$(printf '%s\n' "$declaration" | sed 's/^OpenSpec changes: *//')
  fi
  test -n "$ids" || { echo 'Declare OpenSpec changes: none or comma-separated IDs' >&2; return 1; }
  bash scripts/openspec-gate.sh "$1" "$2" "$ids"
}
code_scope() {
  local merge_base paths path
  merge_base=$(git merge-base "$1" "$2")
  paths=$(git diff --no-renames --name-only "$merge_base" "$2")
  while IFS= read -r path; do
    case "$path" in
      ''|docs/*|openspec/*|README.md|CHANGELOG.md|AGENTS.md|CLAUDE.md|CONTEXT.md|\
      .github/dependabot.yml|.github/pull_request_template.md|\
      tests/fixtures/elasticsearch/readme.md|tests/fixtures/elasticsearch/README.md) ;;
      *) echo true; return ;;
    esac
  done <<< "$paths"
  echo false
}
case "$mode" in
  docs) docs ;;
  rust) rust_checks ;;
  msrv) bash scripts/rust-run.sh "$RUST_MSRV" cargo test --locked --all-features --quiet
        bash scripts/rust-run.sh "$RUST_MSRV" cargo test --locked --no-default-features --quiet ;;
  platform) rust test --locked --test interactive_output --quiet ;;
  elasticsearch) bash scripts/elasticsearch-test.sh ;;
  specs) specs ;;
  scripts) shell_checks ;;
  pr) pr_contract "${2:?Base commit required}" "${3:?Head commit required}" ;;
  scope) code_scope "${2:?Base commit required}" "${3:?Head commit required}" ;;
  all) docs; shell_checks; specs; rust_checks ;;
  *) echo "Usage: $0 [all|docs|scripts|specs|rust|msrv|platform|elasticsearch|pr BASE HEAD|scope BASE HEAD]" >&2; exit 2 ;;
esac
