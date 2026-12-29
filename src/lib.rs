mod export;
mod nested;
use quack_rs::prelude::*;
use rds2rust::{Logical as L, RObject as R};
use std::{io::Read, path::Path, sync::Arc};
type E = ExtensionError;
const LIMIT: u64 = 64 * 1024 * 1024;
fn load(path: &str) -> ExtResult<R> {
    let dir = std::env::var_os("RDS_ROOT")
        .ok_or_else(|| E::new("set RDS_ROOT to a trusted fixture directory"))?;
    if dir.is_empty()
        || Path::new(path).file_name() != Some(path.as_ref())
        || !path.ends_with(".rds")
    {
        return Err(E::new("expected .rds basename"));
    }
    let p = Path::new(&dir).join(path);
    if !p
        .symlink_metadata()
        .map_err(|e| E::new(e.to_string()))?
        .is_file()
    {
        return Err(E::new("regular files only"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(p)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| E::new(e.to_string()))?;
    if bytes.len() as u64 > LIMIT {
        return Err(E::new("file exceeds 64 MiB"));
    }
    Ok(rds2rust::read_rds(&bytes)
        .map_err(|e| E::new(e.to_string()))?
        .object)
}
type Col = (String, R);
fn text(s: &str) -> R {
    R::Character(vec![Some(Arc::from(s))].into())
}
fn info(obj: &R) -> Vec<Col> {
    let class = match obj {
        R::S3Object(s) => s.class.join(","),
        R::DataFrame(_) => "data.frame".into(),
        _ => String::new(),
    };
    vec![
        ("kind".into(), text(obj.variant_name())),
        ("r_class".into(), text(&class)),
    ]
}
fn field(obj: R, key: &str) -> ExtResult<R> {
    let (base, attrs) = match obj {
        R::S3Object(s) => (*s.base, s.attributes),
        R::WithAttributes { object, attributes } => (*object, attributes),
        R::DataFrame(mut df) => {
            return df
                .columns
                .shift_remove(key)
                .ok_or_else(|| E::new("missing field"))
        }
        _ => return Err(E::new("expected named list")),
    };
    let R::List(v) = base else {
        return Err(E::new("expected list"));
    };
    let Some(R::Character(keys)) = attrs.get("names") else {
        return Err(E::new("unnamed list"));
    };
    let mut found = keys
        .as_vec()
        .iter()
        .enumerate()
        .filter(|(_, k)| k.as_deref() == Some(key));
    let (i, _) = found.next().ok_or_else(|| E::new("missing field"))?;
    if found.next().is_some() || keys.as_vec().len() != v.len() {
        return Err(E::new("ambiguous fields"));
    }
    v.into_iter().nth(i).ok_or_else(|| E::new("missing field"))
}
fn extract(obj: R, key: &str) -> ExtResult<Vec<Col>> {
    let value = field(obj, key)?;
    match value {
        R::WithAttributes { object, attributes }
            if attributes.get("dim").is_none() && attributes.get("class").is_none() =>
        {
            let names = attributes
                .get("names")
                .ok_or_else(|| E::new("expected named vector"))?;
            Ok(vec![
                ("term".into(), names.clone()),
                ("value".into(), *object),
            ])
        }
        _ => Err(E::new("expected named atomic vector")),
    }
}
fn shape(x: &R) -> ExtResult<(TypeId, usize)> {
    Ok(match x {
        R::Integer(v) => (TypeId::Integer, v.as_vec().len()),
        R::Real(v) => (TypeId::Double, v.as_vec().len()),
        R::Logical(v) => (TypeId::Boolean, v.as_vec().len()),
        R::Character(v) => (TypeId::Varchar, v.as_vec().len()),
        _ => return Err(E::new(format!("unsupported column {}", x.variant_name()))),
    })
}
fn frame(obj: R) -> ExtResult<Vec<Col>> {
    let R::DataFrame(df) = obj else {
        return Err(E::new("expected data.frame"));
    };
    df.columns
        .into_iter()
        .map(|(name, value)| {
            let value = if let R::Factor(f) = value {
                let mut labels = Vec::new();
                for i in f.values {
                    labels.push(match i {
                        0 | i32::MIN => None,
                        1.. => f
                            .levels
                            .get((i - 1) as usize)
                            .ok_or_else(|| E::new("bad factor code"))?
                            .clone(),
                        _ => return Err(E::new("bad factor code")),
                    })
                }
                R::Character(labels.into())
            } else {
                value
            };
            Ok((name.to_string(), value))
        })
        .collect()
}
#[derive(Clone)]
struct Scan {
    cols: Arc<Vec<Col>>,
    offset: usize,
    rows: usize,
}
fn register(con: libduckdb_sys::duckdb_connection) -> ExtResult<()> {
    for name in ["read_rds", "rds_info", "rds_extract", "rds_at"] {
        let mut b = TableFunctionBuilder::new(name).param(TypeId::Varchar);
        if matches!(name, "rds_extract" | "rds_at") {
            b = b.param(TypeId::Varchar)
        }
        let table = b
            .with_state::<Scan, _>(move |bind| {
                // Each index is declared above for this function.
                let obj = load(&unsafe { bind.get_parameter_value(0) }.as_str()?)?;
                let cols = match name {
                    "read_rds" => frame(obj)?,
                    "rds_info" => info(&obj),
                    "rds_at" => nested::at(obj, &unsafe { bind.get_parameter_value(1) }.as_str()?)?,
                    _ => extract(obj, &unsafe { bind.get_parameter_value(1) }.as_str()?)?,
                };
                let rows = shape(&cols.first().ok_or_else(|| E::new("no columns"))?.1)?.1;
                let mut seen = std::collections::HashSet::new();
                for (k, v) in &cols {
                    let (ty, n) = shape(v)?;
                    if n != rows
                        || k.is_empty()
                        || k.contains('\0')
                        || !seen.insert(k.to_ascii_lowercase())
                    {
                        return Err(E::new("inconsistent columns"));
                    }
                    bind.add_result_column(k, ty);
                }
                Ok(Scan {
                    cols: Arc::new(cols),
                    offset: 0,
                    rows,
                })
            })
            .scan(|s, out| {
                let n = (s.rows - s.offset).min(quack_rs::vector::vector_size() as usize);
                // SAFETY: projection pushdown is off. Bind checks every length and declares
                // the matching physical type. Only rows within the DuckDB vector are written.
                unsafe {
                    for (j, (_, col)) in s.cols.iter().enumerate() {
                        let mut w = out.writer(j);
                        for row in 0..n {
                            let i = s.offset + row;
                            match col {
                                R::Integer(v) => match v.as_vec()[i] {
                                    i32::MIN => w.set_null(row),
                                    x => w.write_i32(row, x),
                                },
                                R::Real(v) => {
                                    let x = v.as_vec()[i];
                                    if x.is_nan() && x.to_bits() as u32 == 1954 {
                                        w.set_null(row)
                                    } else {
                                        w.write_f64(row, x)
                                    }
                                }
                                R::Logical(v) => match v.as_vec()[i] {
                                    L::True => w.write_bool(row, true),
                                    L::False => w.write_bool(row, false),
                                    L::Na => w.set_null(row),
                                },
                                R::Character(v) => match &v.as_vec()[i] {
                                    None => w.set_null(row),
                                    Some(x) => w.write_str(row, x),
                                },
                                _ => return Err(E::new("invalid scan type")),
                            }
                        }
                    }
                    out.set_size(n)
                }
                s.offset += n;
                Ok(())
            })
            .build()?;
        // SAFETY: DuckDB supplies this live connection during extension registration.
        unsafe { table.register(con)? };
    }
    unsafe { export::install(con) }
}
entry_point!(rds_init_c_api, |con| register(con));
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_field() {
        let model = rds2rust::read_rds(include_bytes!("../tests/lm.rds"))
            .unwrap()
            .object;
        assert!(extract(model.clone(), "missing").is_err());
        assert!(extract(model.clone(), "model").is_err());
        let fields = extract(model, "coefficients").unwrap();
        assert_eq!(
            fields[1].1,
            R::Real(vec![37.28512616734203, -5.344471572722679].into())
        );
    }
    #[test]
    fn frame_shape() {
        let df = rds2rust::read_rds(include_bytes!("../tests/frame.rds"))
            .unwrap()
            .object;
        let cols = frame(df).unwrap();
        assert_eq!(cols.len(), 5);
        for (_, col) in cols {
            assert_eq!(shape(&col).unwrap().1, 3)
        }
    }
    #[test]
    fn bad_input() {
        assert!(frame(text("x")).is_err());
        assert!(shape(&R::List(vec![])).is_err());
        assert!(rds2rust::read_rds(b"bad").is_err());
    }
}
