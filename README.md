# duckdb_rds

Read and export R `.rds` objects as SQL tables — no R or Python runtime needed. Uses rds2rust 0.3.1 and quack-rs 0.21.0 (`duckdb-1-5`). Targets the DuckDB 1.5.x and 2.0.x GA hosts.

```sh
make configure
make release          # -> build/release/rds.duckdb_extension
cargo test --locked
bash tests/run.sh     # e2e against the built artifact
RDS_ROOT="$PWD/tests" duckdb -unsigned
```

```sql
LOAD 'build/release/rds.duckdb_extension';
SELECT * FROM read_rds('frame.rds');
SELECT * FROM rds_info('lm.rds');
SELECT * FROM rds_extract('lm.rds','coefficients');
```

Use the unsigned flag only with a trusted local build. Set `RDS_ROOT` to a private directory with immutable inputs and no concurrent writers. SQL readers accept regular `.rds` basenames. Native file reads are independent of DuckDB filesystem policies. Only use trusted SQL and files. The SQL input cap of 64 MiB applies to stored bytes; decompression and parsing can consume much more. The complete object is read at bind time — reprepare after changing files.

- Flat data frames with unique, nonempty column names support integers, doubles, logicals, strings and factor labels. Row names, factor ordering and unused levels are omitted. Ensure source names are unique before serialization because the parser uses a map. Use UTF-8. R `NA` maps to SQL `NULL`; numeric `NaN` stays `NaN`.
- `rds_info` reports the parser kind and the class for S3 objects and data frames. `rds_extract` reads one named atomic vector from an S3 list. No R methods run.
- `target/debug/duckdb_rds input.rds new.rds` (the standalone re-encoder, built with `cargo build`) re-encodes a trusted local file outside DuckDB. It reads the full input without the SQL cap, checks only the root variant on reparse and refuses to overwrite. Keep originals and verify semantics in R. Tests cover a small data frame and a simple `lm`.

## Nested access and export

```sql
SELECT * FROM rds_at('nested.rds','fit/coefficients');
SELECT * FROM rds_at('nested.rds','inner/mat/@dim');
SELECT * FROM rds_at('nested.rds','inner/mat');
COPY (SELECT 1::INTEGER AS id, 2.5::DOUBLE AS score)
TO 'tests/example.rds' (FORMAT RDS, NAMES 'id,score');
```

`rds_at` follows slash-separated named list / S3 / data-frame fields. Use an empty path for the root and `@` for stored attributes. Names containing `/` or starting with `@` cannot be addressed literally. Results support flat frames, basic vectors and two-dimensional atomic matrices in R column order. A `list` value (e.g. the root of `saveRDS(list(...))`) is not a projectable column and is rejected with an actionable error. Matrix dimnames are omitted; attributes normalized away by the parser are unavailable.

`COPY` supports a single new local file directly inside `RDS_ROOT`. Supply the actual destination path from the working directory. Reserve the `tmp_` prefix for DuckDB. Use a fresh filename each time and avoid partition, overwrite, directory and temporary-file options. `RDS_ROOT` is not a sandbox — inputs must be trusted.

The C `COPY` callback exposes types without source column names. Supply comma-separated `NAMES` in column order (outer spaces trimmed, no commas within names) or get `V1, V2, ...`. Use `INTEGER`, `DOUBLE`, `BOOLEAN` or `VARCHAR`. Cast `BIGINT` explicitly. `INT_MIN` is reserved for R `NA`; SQL `NULL` becomes typed `NA`; `NaN` is normalized; NUL characters are rejected. Export buffers one frame with limits of 4096 columns, 4 million cells, 32 MiB of text values and 64 MiB of serialized data.

## Platforms

The extension builds with the standard DuckDB `extension-ci-tools` system (`make`), producing a `C_STRUCT` binary stamped with a `v1.5.6` floor. quack-rs `duckdb-1-5` uses the 1.5.x C-API slot region (layout stable from v1.5.6 through the 2.0 line), so a `v1.5.6`-floor `C_STRUCT` binary loads on both the 1.5.x and 2.0.x GA hosts and is cleanly refused by pre-1.5.6 hosts (out of scope). The `MainDistributionPipeline.yml` workflow builds the 1.5 (variegata) and 2.0 (cyanoptera) distribution lanes and runs a dual-line `LOAD` gate on the built artifact.

## Checks

Run `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`. `bash tests/run.sh` exercises every table function and the `COPY` path against the built artifact and prints the R command to validate the outputs. The example fixtures were generated with R 4.6; regenerate by running `Rscript fixtures.R` from `tests/` in a clean checkout. The `lm` fixture uses the built-in `mtcars` dataset.
## Regular time series

Use `TS 'year,period,frequency'` to export a numeric R `ts` vector or a multivariate `mts` matrix. Omit `TS` for the usual data frame. With `RDS_ROOT` set to `tests`, run from the repository root using a fresh output name.

```sql
COPY (SELECT i::INTEGER, i::DOUBLE, (i*2)::INTEGER FROM range(1,9) t(i))
TO 'tests/quarter.rds' (FORMAT RDS, TS '2024,4,4', NAMES 'sales,cost');
FROM rds_at('quarter.rds','@tsp');
FROM rds_at('quarter.rds','');
```

The first column must be an INTEGER permutation of 1 through N. It determines observation order and counts toward the buffer limits. Supply at least one observation. Include a row with NULL values for a missing period. Remaining columns must be INTEGER or DOUBLE and are stored as doubles. `NAMES` covers only these value columns. A single series is unnamed. Matrices retain column names in R and project as `V1`, `V2`, ... in SQL.

Use integer years from -9999 through 9999 and `1 <= period <= frequency <= 366`. Periods are equally spaced within each year. A frequency of 365 does not adjust for leap years. Read numeric values with `rds_at(file,'')` and the start, end and frequency separately with `rds_at(file,'@tsp')`.
