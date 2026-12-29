#!/usr/bin/env bash
set -euo pipefail
export RDS_ROOT="$PWD/tests"
sql(){ "${DUCKDB:-duckdb}" -init /dev/null -unsigned -list -noheader -bail -c "LOAD './build/rds.duckdb_extension'; $1"; }
check(){ local got; got=$(sql "$1"); [[ $got == "$2" ]] || { printf 'Failed %s\nGot %s\n' "$1" "$got"; exit 1; }; }
reject(){ local msg; if msg=$(sql "$1" 2>&1); then exit 1; fi; [[ $msg == *"$2"* ]] || { printf '%s\n' "$msg"; exit 1; }; }
check "from read_rds('frame.rds')" $'7|NULL|true|甲|乙\nNULL|nan|false|NULL|甲\n0|1.25|NULL||NULL'
check "select count(*) from read_rds('empty.rds')" 0
check "prepare t as select count(*),sum(i) from read_rds('long.rds');execute t;execute t" $'5000|15000\n5000|15000'
check "from rds_info('lm.rds')" 'S3Object|lm'
check "from rds_extract('lm.rds','coefficients')" $'(Intercept)|37.28512616734203\nwt|-5.344471572722679'
check "select count(*) from rds_extract('lm.rds','residuals')" 32
reject "from read_rds('lm.rds')" 'expected data.frame'
reject "from rds_extract('lm.rds','missing')" 'missing field'
reject "from rds_extract('lm.rds','model')" 'expected named atomic vector'
reject "from rds_info('../tests/lm.rds')" 'basename'
reject "from rds_info(NULL)" 'NULL'
work=$(mktemp -d build/check.XXXXXXXX)
export RDS_ROOT="$PWD/$work"
ln -s "$PWD/tests/lm.rds" "$work/link.rds"
reject "from rds_info('link.rds')" 'regular files only'
printf bad > "$work/bad.rds"
reject "from rds_info('bad.rds')" 'magic byte'
for obj in lm frame; do
  target/debug/duckdb_rds "tests/$obj.rds" "$work/$obj.rds"
  if target/debug/duckdb_rds tests/lm.rds "$work/$obj.rds" 2>/dev/null; then exit 1; fi
done
check "from read_rds('frame.rds')" $'7|NULL|true|甲|乙\nNULL|nan|false|NULL|甲\n0|1.25|NULL||NULL'
check "from rds_extract('lm.rds','coefficients')" $'(Intercept)|37.28512616734203\nwt|-5.344471572722679'
printf 'SQL and CLI passed. Check in R from repo root with RDS_OUTPUT=%s Rscript tests/check.R\n' "$work"
