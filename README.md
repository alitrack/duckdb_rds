# duckdb_rds

Local Linux x86-64 preview for trusted RDS files. Uses rds2rust 0.3.1 and quack-rs 0.21.0. No R or Python runtime is needed to query files.

```sh
bash build.sh
bash tests/run.sh
RDS_ROOT="$PWD/tests" duckdb -unsigned
```

```sql
LOAD './build/rds.duckdb_extension';
SELECT * FROM read_rds('frame.rds');
SELECT * FROM rds_info('lm.rds');
SELECT * FROM rds_extract('lm.rds','coefficients');
```

Use the unsigned flag only with a trusted local build. Set RDS_ROOT to a private, immutable directory. SQL accepts regular .rds basenames. Native file reads are independent of DuckDB filesystem policies. Only use trusted SQL and files. The SQL input cap of 64 MiB applies to stored bytes. Decompression and parsing can consume much more memory. The complete object is read at bind time. Reprepare after changing files.

- Flat data frames with unique, nonempty column names support integers, doubles, logicals, strings and factor labels. Row names, factor ordering and unused levels are omitted. Ensure source names are unique before serialization because the parser uses a map. Use UTF-8. R NA maps to SQL NULL and numeric NaN stays NaN.
- Info reports the parser kind and the class for S3 objects and data frames. Extraction reads one named atomic vector from an S3 list. No R methods run.
- `target/debug/duckdb_rds input.rds new.rds` experimentally re-encodes a trusted local file outside DuckDB. It reads the full input without the SQL cap, checks only the root variant on reparse and refuses overwrite. Keep originals and verify semantics in R. Tests cover a small data frame and a simple lm. SQL COPY and model creation are out of scope.

## Checks

Run `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`. Run `DUCKDB=duckdb156 bash tests/run.sh` for a second CLI. Each run prints the R command to validate the new outputs. The example fixtures were generated with R 4.6 in webR. Regenerate by running `Rscript fixtures.R` from tests in a clean checkout. The lm fixture uses the built-in mtcars dataset.
