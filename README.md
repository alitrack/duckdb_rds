# duckdb_rds

Local x86-64 preview for trusted RDS files. Uses rds2rust 0.3.1 and quack-rs 0.21.0. No R or Python runtime is needed to query files.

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

Use the unsigned flag only with a trusted local build. Set RDS_ROOT to a private directory with immutable inputs and no concurrent writers. SQL readers accept regular .rds basenames. Native file reads are independent of DuckDB filesystem policies. Only use trusted SQL and files. The SQL input cap of 64 MiB applies to stored bytes. Decompression and parsing can consume much more memory. The complete object is read at bind time. Reprepare after changing files.

- Flat data frames with unique, nonempty column names support integers, doubles, logicals, strings and factor labels. Row names, factor ordering and unused levels are omitted. Ensure source names are unique before serialization because the parser uses a map. Use UTF-8. R NA maps to SQL NULL and numeric NaN stays NaN.
- Info reports the parser kind and the class for S3 objects and data frames. Extraction reads one named atomic vector from an S3 list. No R methods run.
- `target/debug/duckdb_rds input.rds new.rds` experimentally re-encodes a trusted local file outside DuckDB. It reads the full input without the SQL cap, checks only the root variant on reparse and refuses overwrite. Keep originals and verify semantics in R. Tests cover a small data frame and a simple lm. Creating models from scratch is out of scope.

## Nested access and export

```sql
SELECT * FROM rds_at('nested.rds','fit/coefficients');
SELECT * FROM rds_at('nested.rds','inner/mat/@dim');
SELECT * FROM rds_at('nested.rds','inner/mat');
COPY (SELECT 1::INTEGER AS id, 2.5::DOUBLE AS score)
TO 'tests/example.rds' (FORMAT RDS, NAMES 'id,score');
```

`rds_at` follows slash-separated named list, S3 or data-frame fields. Use an empty path for the root and `@` for stored attributes. Names containing `/` or starting with `@` cannot be addressed literally. Results support flat frames, basic vectors and two-dimensional atomic matrices in R column order. Matrix dimnames are omitted. Attributes normalized away by the parser are unavailable.

`COPY` supports a single new local file directly inside RDS_ROOT. Supply the actual destination path from the working directory. Reserve the `tmp_` prefix for DuckDB. Use a fresh filename each time and avoid partition, overwrite, directory and temporary-file options. DuckDB itself can perform filesystem operations outside extension callbacks. RDS_ROOT is not a sandbox. Inputs must be trusted.

The C COPY callback exposes types without source column names. Supply comma-separated NAMES in column order (outer spaces trimmed, no commas within names) or get V1, V2, etc. Use INTEGER, DOUBLE, BOOLEAN or VARCHAR. Cast BIGINT explicitly. INT_MIN is reserved for R NA. SQL NULL becomes typed NA and NaN is normalized. NUL characters are rejected. Export buffers one frame with limits of 4096 columns, 4 million cells, 32 MiB of text values and 64 MiB of serialized data. Memory use can exceed these limits.

## Platforms

Local unsigned builds use version-sensitive COPY callbacks and stamp a `v1.5.6` minimum (quack-rs `duckdb-1-5` uses the unstable C-API region, whose slot layout changed at 1.5.0; pre-1.5.6 hosts are rejected at load, so they are out of scope). Tested on Linux DuckDB 1.5.6 and 2.0.1. `bash build.sh windows_amd64` cross-builds with the Rust x86_64-pc-windows-gnu target and MinGW on Linux. Load `build/windows_amd64/rds.duckdb_extension` with the Windows CLI. Native-Windows smoke tests (Windows duckdb 1.5.6 and 2.0.1 CLIs, not Wine) pass for every function and for `COPY TO RDS`, with values bit-identical to the Linux builds.

## Checks

Run `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`. Run `DUCKDB=duckdb156 bash tests/run.sh` for a second CLI. Each run prints the R command to validate the new outputs. The example fixtures were generated with R 4.6 in webR. Regenerate by running `Rscript fixtures.R` from tests in a clean checkout. The lm fixture uses the built-in mtcars dataset.
