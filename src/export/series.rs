use super::*;

#[derive(Clone, Copy)]
pub(super) struct Series {
    start: f64,
    frequency: f64,
}
impl Series {
    pub(super) fn parse(spec: &str) -> ExtResult<Self> {
        let invalid = || {
            E::new("TS expects year,period,frequency with year in -9999..9999 and 1 <= period <= frequency <= 366")
        };
        let mut parts = spec.split(',').map(|s| s.trim().parse::<i32>());
        let (Some(Ok(y)), Some(Ok(p)), Some(Ok(f)), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(invalid());
        };
        if !(-9999..=9999).contains(&y) || !(1..=366).contains(&f) || !(1..=f).contains(&p) {
            return Err(invalid());
        }
        Ok(Self {
            start: y as f64 + (p - 1) as f64 / f as f64,
            frequency: f as f64,
        })
    }
    pub(super) fn object(self, cols: Vec<Col>, n: usize) -> ExtResult<R> {
        if n == 0 || cols.len() < 2 {
            return Err(E::new("TS requires observations and a value column"));
        }
        let mut iter = cols.into_iter();
        let Some((_, R::Integer(keys))) = iter.next() else {
            return Err(E::new("TS needs INTEGER positions"));
        };
        if keys.as_vec().len() != n {
            return Err(E::new("TS position count mismatch"));
        }
        // Sink calls may arrive out of order. Scatter by explicit one-based position.
        let mut index = vec![usize::MAX; n];
        for (row, &k) in keys.as_vec().iter().enumerate() {
            if k < 1 || k as usize > n || index[k as usize - 1] != usize::MAX {
                return Err(E::new("TS positions must be a permutation of 1..N"));
            }
            index[k as usize - 1] = row;
        }
        let width = iter.len();
        let mut names = Vec::new();
        let mut data = Vec::with_capacity(n * width);
        for (name, col) in iter {
            names.push(Some(Arc::from(name)));
            match col {
                R::Real(v) if v.as_vec().len() == n => {
                    data.extend(index.iter().map(|&i| v.as_vec()[i]))
                }
                R::Integer(v) if v.as_vec().len() == n => {
                    data.extend(index.iter().map(|&i| match v.as_vec()[i] {
                        i32::MIN => f64::from_bits(0x7ff00000000007a2),
                        x => x as f64,
                    }))
                }
                _ => return Err(E::new("TS expects aligned numeric columns")),
            }
        }
        let mut attrs = rds2rust::Attributes::new();
        let classes = if width > 1 {
            attrs.insert(
                "dim".into(),
                R::Integer(vec![n as i32, width as i32].into()),
            );
            attrs.insert(
                "dimnames".into(),
                R::List(vec![R::Null, R::Character(names.into())]),
            );
            vec!["mts", "ts", "matrix", "array"]
        } else {
            vec!["ts"]
        };
        attrs.insert(
            "tsp".into(),
            R::Real(
                vec![
                    self.start,
                    self.start + (n - 1) as f64 / self.frequency,
                    self.frequency,
                ]
                .into(),
            ),
        );
        attrs.insert(
            "class".into(),
            R::Character(
                classes
                    .into_iter()
                    .map(|s| Some(Arc::from(s)))
                    .collect::<Vec<_>>()
                    .into(),
            ),
        );
        Ok(R::WithAttributes {
            object: Box::new(R::Real(data.into())),
            attributes: attrs,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_short_buffers_before_projection() {
        let spec = Series::parse("2024,1,4").unwrap();
        for (keys, values) in [(vec![1, 2], vec![3, 4, 5]), (vec![1, 2, 3], vec![4, 5])] {
            let cols = vec![
                ("i".into(), R::Integer(keys.into())),
                ("x".into(), R::Integer(values.into())),
            ];
            assert!(spec.object(cols, 3).is_err());
        }
    }
}
