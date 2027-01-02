#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."   # repo root
# Build the extension with the standard extension-ci-tools flow (debug: fast; also
# compiles the standalone duckdb_rds re-encoder bin at target/debug/). Skipped if
# the artifact is already fresh.
if [ ! -x ./build/debug/rds.duckdb_extension ]; then
  make debug
fi
export RDS_ROOT="$PWD/tests"
sql(){ "${DUCKDB:-duckdb}" -init /dev/null -unsigned -list -noheader -bail -c "LOAD './build/debug/rds.duckdb_extension'; $1"; }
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
check "from rds_at('nested.rds','inner/mat')" $'1.0|3.0|5.0\n2.0|4.0|6.0'
check "from rds_at('nested.rds','inner/mat/@dim')" $'2\n3'
check "from rds_at('nested.rds','inner/tbl')" $'2\n5'
check "from rds_at('nested.rds','inner/vec')" $'3\nNULL'
check "from rds_at('nested.rds','fit/coefficients/@names')" $'(Intercept)\nwt'
check "from rds_at('nested.rds','fit/coefficients')" $'(Intercept)|37.28512616734203\nwt|-5.344471572722679'
reject "from rds_at('nested.rds','inner/nosuch')" 'missing field'
reject "from rds_at('nested.rds','inner//tbl')" 'empty path'
# A list root (empty path on a list) has no columns to project.
reject "from rds_at('nested.rds','')" 'cannot be projected as columns'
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
sql "copy (select * from (values (7, NULL::double, true, '甲'), (NULL, 'NaN'::double, false, NULL), (0, 1.25, NULL, '')) x) to '$work/sql.rds' (format rds, names 'id,x,ok,txt')"
check "from read_rds('sql.rds')" $'7|NULL|true|甲\nNULL|nan|false|NULL\n0|1.25|NULL|'
sql "copy (select i::int from range(5000) t(i) order by i) to '$work/seq.rds' (format rds)"
check "select count(*),sum(V1) from read_rds('seq.rds')" '5000|12497500'
sql "copy (select 1 where false) to '$work/zero.rds' (format rds)"
check "select count(*) from read_rds('zero.rds')" 0
reject "copy (select 1) to '$work/sql.rds' (format rds)" 'refusing temporary'
check "select sum(id) from read_rds('sql.rds')" 7
reject "copy (select 2::bigint) to '$work/no.rds' (format rds)" 'unsupported RDS type'
reject "copy (select 1,2) to '$work/no.rds' (format rds,names 'a,A')" 'invalid RDS column names'
reject "copy (select '-2147483648'::int) to '$work/no.rds' (format rds)" 'INT_MIN'
reject "copy (select 1) to '$work/../no.rds' (format rds)" 'inside RDS_ROOT'
sql "copy (select i::int,i::double from range(1,5001) t(i) order by i desc) to '$work/ts.rds' (format rds, ts '2024,12,12')"
check "from rds_at('ts.rds','') limit 3" $'1.0\n2.0\n3.0'
check "select count(*),sum(value) from rds_at('ts.rds','')" '5000|12502500.0'
sql "copy (from (values (2,NULL::int,7.5::double),(1,3,8),(3,4,9))) to '$work/mts.rds' (format rds, names 'a,b', ts '2024,4,4')"
check "from rds_at('mts.rds','@tsp')" $'2024.75\n2025.25\n4.0'
check "from rds_at('mts.rds','')" $'3.0|8.0\nNULL|7.5\n4.0|9.0'
reject "copy (select 1,2) to '$work/no.rds' (format rds, ts '2024,5,4')" 'TS expects'
if msg=$(sql "copy (select 1,2) to '$work/no.rds' (format rds, ts NULL)" 2>&1); then exit 1; fi
[[ $msg == *'NULL is not supported'* || $msg == *'expected non-null RDS option'* ]]
reject "copy (select 1,true) to '$work/no.rds' (format rds, ts '2024,1,4')" 'TS expects'
reject "copy (select 1,2 where false) to '$work/no.rds' (format rds, ts '2024,1,4')" 'TS requires observations'
for k in 1 3 NULL; do
  reject "copy (from (values (1,7),($k,8))) to '$work/no.rds' (format rds, ts '2024,1,4')" 'permutation'
done
sql "copy (from (values (1,NULL::integer,'NaN'::double),(2,3,4))) to '$work/missing.rds' (format rds, ts '2024,1,4')"
check "from rds_at('missing.rds','')" $'NULL|nan\n3.0|4.0'
[[ ! -e $work/no.rds ]]
printf 'SQL and CLI passed. Check in R from repo root with RDS_OUTPUT=%s Rscript tests/check.R\n' "$work"
