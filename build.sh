#!/usr/bin/env bash
set -euo pipefail
# This build uses quack-rs feature `duckdb-1-5` (unstable C-API region), whose slot
# layout changed at 1.5.0. Stamp the floor at v1.5.6 (first stable layout) so
# pre-1.5.6 hosts are rejected at load instead of misdispatching. 1.5.6 and 2.0.1
# are the supported targets; lower versions are out of scope.
export DUCKDB_EXTENSION_NAME=rds DUCKDB_EXTENSION_MIN_DUCKDB_VERSION=v1.5.6
target_dir=${CARGO_TARGET_DIR:-target}
platform=${1:-linux_amd64}
case "$platform" in
  linux_amd64)
    [[ $(uname -sm) == 'Linux x86_64' ]]
    cargo build --locked
    input="$target_dir/debug/librds.so"
    dir=build ;;
  windows_amd64)
    cargo build --locked --target x86_64-pc-windows-gnu
    input="$target_dir/x86_64-pc-windows-gnu/debug/rds.dll"
    dir=build/windows_amd64 ;;
  *) exit 2 ;;
esac
mkdir -p "$dir"
out="$dir/rds.duckdb_extension"
# Local unsigned extension. COPY uses version-sensitive C API slots.
{
  cat "$input"
  printf '\x00\x93\x04\x10duckdb_signature\x80\x04'
  for field in '' '' '' C_STRUCT 0.2.0 v1.5.6 "$platform" 4; do
    printf '%-32s' "$field" | tr ' ' '\000'
  done
  printf '%0256d' 0 | tr '0' '\000'
} > "$out.new"
mv "$out.new" "$out"
