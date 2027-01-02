//! COPY TO for trusted local files. DuckDB's C API exposes types but no names.
use super::*;
use libduckdb_sys as db;
use quack_rs::copy_function::*;
use std::{io::Write, path::PathBuf, sync::Mutex};

mod series;
use series::Series;
struct Schema {
    fields: Vec<(String, TypeId)>,
    series: Option<Series>,
}
struct Buffer {
    path: PathBuf,
    series: Option<Series>,
    cols: Vec<Col>,
    rows: usize,
    strings: usize,
}
type State = Mutex<Buffer>;
// The callback info and chunk pointers are live only for their DuckDB call.
// All bind/global pointers below are installed by this same registration.
macro_rules! guard {
    ($b:ident,$body:block) => {{
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> ExtResult<()> { $body }));
        match result {
            Ok(Ok(())) => (),
            Ok(Err(e)) => $b.set_error(&e.to_string()),
            Err(_) => $b.set_error("RDS export panic"),
        }
    }};
}
unsafe extern "C" fn bind(raw: db::duckdb_copy_function_bind_info) {
    let b = CopyBindInfo::new(raw);
    guard!(b, {
        let n = b.column_count() as usize;
        if n == 0 || n > 4096 {
            return Err(E::new("expected 1..4096 columns"));
        }
        let mut names: Option<Vec<String>> = None;
        let mut series = None;
        if let Some(o) = b.options().filter(|x| !x.is_sql_null()) {
            for (i, key) in o.struct_field_names().iter().enumerate() {
                let child = o
                    .struct_child(i as _)
                    .filter(|v| !v.is_sql_null())
                    .ok_or_else(|| E::new("expected non-null RDS option"))?;
                match key.as_str() {
                    "NAMES" => {
                        names = Some(
                            child
                                .as_str()?
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .collect(),
                        )
                    }
                    "TS" => series = Some(Series::parse(&child.as_str()?)?),
                    _ => return Err(E::new("only NAMES and TS are supported")),
                }
            }
        }
        let width = n - usize::from(series.is_some());
        if width == 0 {
            return Err(E::new("TS requires a value column"));
        }
        let names = names.unwrap_or_else(|| (1..=width).map(|i| format!("V{i}")).collect());
        let mut seen = std::collections::HashSet::new();
        if names.len() != width
            || names
                .iter()
                .any(|k| k.is_empty() || k.contains('\0') || !seen.insert(k.to_ascii_lowercase()))
        {
            return Err(E::new("invalid RDS column names"));
        }
        let mut schema = Vec::new();
        let names = series.iter().map(|_| String::new()).chain(names);
        for (i, name) in names.into_iter().enumerate() {
            let t = b
                .column_type(i as u64)
                .and_then(|x| x.try_get_type_id())
                .ok_or_else(|| E::new("unknown column type"))?;
            if !matches!(
                t,
                TypeId::Integer | TypeId::Double | TypeId::Boolean | TypeId::Varchar
            ) {
                return Err(E::new(format!(
                    "unsupported RDS type {t:?}; cast explicitly"
                )));
            }
            if series.is_some()
                && ((i == 0 && t != TypeId::Integer)
                    || (i > 0 && !matches!(t, TypeId::Double | TypeId::Integer)))
            {
                return Err(E::new(
                    "TS expects INTEGER positions followed by INTEGER or DOUBLE values",
                ));
            }
            schema.push((name, t));
        }
        b.set_bind_data_typed(Schema {
            fields: schema,
            series,
        });
        Ok(())
    });
}
unsafe extern "C" fn init(raw: db::duckdb_copy_function_global_init_info) {
    let b = CopyGlobalInitInfo::new(raw);
    guard!(b, {
        let path = PathBuf::from(b.get_file_path()?); // Both supported hosts use tmp_<basename> before replacing an existing file.
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| s.starts_with("tmp_"))
        {
            return Err(E::new("refusing temporary or existing target"));
        }
        let root = std::env::var_os("RDS_ROOT")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| E::new("set RDS_ROOT"))?;
        let parent = path.parent().ok_or_else(|| E::new("expected parent"))?;
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        let canon = |p: &Path| p.canonicalize().map_err(|e| E::new(e.to_string()));
        if canon(dir)? != canon(Path::new(&root))? || path.extension() != Some("rds".as_ref()) {
            return Err(E::new("use a fresh .rds path inside RDS_ROOT"));
        }
        let mut cols = vec![];
        let schema = b
            .bind_data_ref::<Schema>()
            .ok_or_else(|| E::new("missing schema"))?;
        for (k, t) in &schema.fields {
            let v = match t {
                TypeId::Integer => R::Integer(vec![].into()),
                TypeId::Double => R::Real(vec![].into()),
                TypeId::Boolean => R::Logical(vec![].into()),
                TypeId::Varchar => R::Character(vec![].into()),
                _ => return Err(E::new("unsupported type")),
            };
            cols.push((k.clone(), v))
        }
        b.set_global_state_typed(Mutex::new(Buffer {
            path,
            cols,
            series: schema.series,
            rows: 0,
            strings: 0,
        }));
        Ok(())
    });
}
unsafe extern "C" fn sink(raw: db::duckdb_copy_function_sink_info, chunk: db::duckdb_data_chunk) {
    let b = CopySinkInfo::new(raw);
    guard!(b, {
        let mut s = b
            .global_state_ref::<State>()
            .ok_or_else(|| E::new("missing state"))?
            .lock()
            .map_err(|_| E::new("poisoned state"))?;
        let n = db::duckdb_data_chunk_get_size(chunk) as usize;
        if db::duckdb_data_chunk_get_column_count(chunk) as usize != s.cols.len()
            || s.rows + n > 4_000_000 / s.cols.len()
        {
            return Err(E::new("RDS schema mismatch or over 4M cells"));
        }
        let mut size = s.strings;
        // COPY delivers flat vectors in bind order. Read only valid rows using the bound type.
        for (j, (_, col)) in s.cols.iter_mut().enumerate() {
            let r = VectorReader::new(chunk, j);
            for i in 0..n {
                let valid = r.is_valid(i);
                match col {
                    R::Real(v) => v.as_vec_mut().push(if valid {
                        let x = r.read_f64(i);
                        if x.is_nan() {
                            f64::NAN
                        } else {
                            x
                        }
                    } else {
                        f64::from_bits(0x7ff00000000007a2)
                    }),
                    R::Integer(v) => v.as_vec_mut().push(if valid {
                        let x = r.read_i32(i);
                        if x == i32::MIN {
                            return Err(E::new("INT_MIN is reserved for R NA"));
                        }
                        x
                    } else {
                        i32::MIN
                    }),
                    R::Logical(v) => v.as_vec_mut().push(if !valid {
                        L::Na
                    } else if r.read_bool(i) {
                        L::True
                    } else {
                        L::False
                    }),
                    R::Character(v) => v.as_vec_mut().push(if valid {
                        let x = r.try_read_str(i).map_err(|_| E::new("invalid UTF-8"))?;
                        size += x.len();
                        if size > 32 * 1024 * 1024 || x.contains('\0') {
                            return Err(E::new("NUL or over 32 MiB of strings"));
                        }
                        Some(Arc::from(x))
                    } else {
                        None
                    }),
                    _ => return Err(E::new("unexpected type")),
                }
            }
        }
        s.strings = size;
        s.rows += n;
        Ok(())
    });
}
unsafe extern "C" fn finish(raw: db::duckdb_copy_function_finalize_info) {
    let b = CopyFinalizeInfo::new(raw);
    guard!(b, {
        let mut s = b
            .global_state_ref::<State>()
            .ok_or_else(|| E::new("missing state"))?
            .lock()
            .map_err(|_| E::new("poisoned state"))?;
        let cols = std::mem::take(&mut s.cols);
        let df = if let Some(series) = s.series {
            series.object(cols, s.rows)?
        } else {
            let columns = cols.into_iter().map(|(k, v)| (Arc::from(k), v)).collect();
            let row_names = (1..=s.rows)
                .map(|i| Some(Arc::from(i.to_string())))
                .collect();
            R::DataFrame(Box::new(rds2rust::DataFrameData { columns, row_names }))
        };
        let data = rds2rust::write_rds(&df).map_err(|e| E::new(e.to_string()))?;
        if data.len() as u64 > LIMIT {
            return Err(E::new("RDS exceeds 64 MiB"));
        }
        let mut f = tempfile::NamedTempFile::new_in(
            s.path.parent().ok_or_else(|| E::new("missing parent"))?,
        )
        .map_err(|e| E::new(e.to_string()))?;
        f.write_all(&data).map_err(|e| E::new(e.to_string()))?;
        f.persist_noclobber(&s.path)
            .map_err(|e| E::new(e.to_string()))?;
        Ok(())
    });
}
pub(super) unsafe fn install(con: db::duckdb_connection) -> ExtResult<()> {
    CopyFunctionBuilder::try_new("rds")?
        .bind(bind)
        .global_init(init)
        .sink(sink)
        .finalize(finish)
        .register(con)
}
