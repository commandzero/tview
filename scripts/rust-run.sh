#!/usr/bin/env bash
set -euo pipefail
toolchain=${1:?Usage: rust-run.sh TOOLCHAIN COMMAND [ARGS...]}
shift
cargo_bin=$(rustup which --toolchain "$toolchain" cargo)
export PATH="${cargo_bin%/*}:$PATH"
exec rustup run "$toolchain" "$@"
