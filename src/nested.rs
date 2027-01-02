use super::*;
// Slash paths address named fields. An @ prefix selects a stored attribute.
pub(super) fn at(mut obj: R, path: &str) -> ExtResult<Vec<Col>> {
    if !path.is_empty() {
        for key in path.split('/') {
            if key.is_empty() {
                return Err(E::new("empty path segment"));
            }
            obj = if let Some(attr) = key.strip_prefix('@') {
                let attrs = match obj {
                    R::WithAttributes { attributes, .. } => attributes,
                    R::S3Object(s) => s.attributes,
                    _ => return Err(E::new("no stored attributes")),
                };
                attrs
                    .get(attr)
                    .ok_or_else(|| E::new("missing attribute"))?
                    .clone()
            } else {
                field(obj, key)?
            };
        }
    }
    match obj {
        R::DataFrame(_) => frame(obj),
        R::S3Object(s) if s.class.iter().any(|c| c.as_ref() == "ts") => {
            if !matches!(*s.base, R::Real(_) | R::Integer(_)) {
                return Err(E::new("expected numeric ts values"));
            }
            if let Some(dim) = s.attributes.get("dim") {
                matrix(*s.base, dim)
            } else {
                Ok(vec![("value".into(), *s.base)])
            }
        }
        R::WithAttributes { object, attributes } => {
            if attributes.get("class").is_some() {
                return Err(E::new("unsupported class"));
            }
            if let Some(dim) = attributes.get("dim") {
                return matrix(*object, dim);
            }
            // A named list (e.g. the root of a saveRDS(list(...))) carries a names
            // attribute but is not a projectable column. Surface a clear error instead
            // of the binder's "unsupported column List".
            if matches!(*object, R::List(_)) {
                Err(E::new(
                    "a list cannot be projected as columns; use a path to a \
                           data.frame, matrix or named vector (e.g. 'fit/coefficients')",
                ))?
            }
            let mut out = vec![];
            if let Some(names) = attributes.get("names") {
                out.push(("term".into(), names.clone()))
            }
            out.push(("value".into(), *object));
            Ok(out)
        }
        // A bare list (the root, or a list field) has no columns to project. Surface a
        // clear error here rather than the binder's cryptic "unsupported column List".
        R::List(items) if items.iter().any(|v| !matches!(v, R::List(_))) => Err(E::new(
            "a list cannot be projected as columns; use a path to a \
             data.frame, matrix or named vector (e.g. 'fit/coefficients')",
        )),
        _ => Ok(vec![("value".into(), obj)]),
    }
}
fn matrix(obj: R, dim: &R) -> ExtResult<Vec<Col>> {
    let R::Integer(d) = dim else {
        return Err(E::new("invalid dim"));
    };
    let &[rows, cols] = d.as_vec().as_slice() else {
        return Err(E::new("expected 2D matrix"));
    };
    if rows < 0
        || !(1..=4096).contains(&cols)
        || (rows as usize).checked_mul(cols as usize) != Some(shape(&obj)?.1)
    {
        return Err(E::new("invalid matrix shape or over 4096 columns"));
    }
    // R stores each matrix column contiguously.
    let mut out = vec![];
    for i in 0..cols as usize {
        let span = i * rows as usize..(i + 1) * rows as usize;
        let part = match &obj {
            R::Integer(v) => R::Integer(v.as_vec()[span].to_vec().into()),
            R::Logical(v) => R::Logical(v.as_vec()[span].to_vec().into()),
            R::Real(v) => R::Real(v.as_vec()[span].to_vec().into()),
            R::Character(v) => R::Character(v.as_vec()[span].to_vec().into()),
            _ => return Err(E::new("unsupported matrix")),
        };
        out.push((format!("V{}", i + 1), part))
    }
    Ok(out)
}
