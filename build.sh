#!/usr/bin/env bash
set -euo pipefail
export DUCKDB_EXTENSION_NAME=rds DUCKDB_EXTENSION_MIN_DUCKDB_VERSION=v1.2.0
cargo build --locked
mkdir -p build
out=build/rds.duckdb_extension
# Stable C API metadata, Linux x86_64. Leave the signature empty for local tests.
[[ $(uname -sm) == 'Linux x86_64' ]]
{
  cat target/debug/librds.so
  printf '\x00\x93\x04\x10duckdb_signature\x80\x04'
  for field in '' '' '' C_STRUCT 0.1.0 v1.2.0 linux_amd64 4; do
    printf '%-32s' "$field" | tr ' ' '\000'
  done
  printf '%0256d' 0 | tr '0' '\000'
} > "$out.new"
mv "$out.new" "$out"
