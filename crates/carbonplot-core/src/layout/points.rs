use serde_json::Value;
use std::sync::Arc;

pub type IndexedXyz = (usize, [f64; 3]);

/// Full-resolution XYZ samples with the original row positions of valid points.
pub struct XyzSamples {
    pub(crate) len: usize,
    pub(crate) points: Arc<[IndexedXyz]>,
}

impl XyzSamples {
    pub fn from_rows(rows: impl ExactSizeIterator<Item = Option<[f64; 3]>>) -> Self {
        let len = rows.len();
        let mut points = Vec::with_capacity(len);
        points.extend(rows.enumerate().filter_map(|(index, row)| {
            let point = row?;
            point
                .iter()
                .all(|value| value.is_finite())
                .then_some((index, point))
        }));
        Self {
            len,
            points: points.into(),
        }
    }

    pub(crate) fn from_entry(entry: &Value) -> Result<Self, &'static str> {
        let [x, y, z] = ["x", "y", "z"].map(|axis| {
            entry[axis]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
        });
        if x.len() != y.len() || x.len() != z.len() {
            return Err("XYZ rendering requires aligned X/Y/Z arrays");
        }
        Ok(Self::from_rows(x.iter().zip(y).zip(z).map(
            |((x, y), z)| Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        )))
    }
}
#[derive(Clone, Debug)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_transport.rs:14-32
// Source file SHA-256: d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037
pub struct OwnedPoints {
    points: Vec<(usize, [f64; 2])>,
    identities: Vec<Value>,
    xyz: Option<Arc<[IndexedXyz]>>,
}
impl OwnedPoints {
    pub fn from_ordered_line(entry: &Value, line: &[[f64; 2]]) -> Self {
        Self {
            points: line.iter().copied().enumerate().collect(),
            xyz: None,
            identities: entry["indices"].as_array().cloned().unwrap_or_default(),
        }
    }

    pub fn from_entry(entry: &Value) -> Self {
        let points = entry["x"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(entry["y"].as_array().into_iter().flatten())
            .enumerate()
            .filter_map(|(i, (x, y))| x.as_f64().zip(y.as_f64()).map(|(x, y)| (i, [x, y])))
            .collect();
        Self {
            points,
            xyz: None,
            identities: entry["indices"].as_array().cloned().unwrap_or_default(),
        }
    }

    pub fn from_xyz_entry(entry: &Value) -> Self {
        let [x, y, z] = ["x", "y", "z"].map(|axis| entry[axis].as_array().into_iter().flatten());
        let points = x
            .zip(y)
            .zip(z)
            .enumerate()
            .filter_map(|(source, ((x, y), z))| {
                Some((source, [x.as_f64()?, y.as_f64()?, z.as_f64()?]))
            })
            .collect::<Vec<_>>();
        Self {
            points: Vec::new(),
            identities: Vec::new(),
            xyz: Some(points.into()),
        }
    }

    pub fn from_xyz_samples(samples: &XyzSamples) -> Self {
        Self {
            points: Vec::new(),
            identities: Vec::new(),
            xyz: Some(Arc::clone(&samples.points)),
        }
    }

    pub fn xyz(&self) -> Option<Arc<[IndexedXyz]>> {
        self.xyz.clone()
    }

    pub fn len(&self) -> usize {
        self.xyz.as_ref().map_or(self.points.len(), |xyz| xyz.len())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn scan_coordinates(&self) -> (Vec<f64>, Vec<f64>) {
        if let Some(xyz) = &self.xyz {
            return xyz.iter().map(|(_, [x, y, _])| (*x, *y)).unzip();
        }
        self.points.iter().map(|(_, [x, y])| (*x, *y)).unzip()
    }
    pub fn ordinate_values(&self, range: std::ops::Range<usize>) -> Option<Vec<f64>> {
        if let Some(xyz) = &self.xyz {
            return Some(xyz.get(range)?.iter().map(|(_, [_, y, _])| *y).collect());
        }
        Some(
            self.points
                .get(range)?
                .iter()
                .map(|(_, [_, y])| *y)
                .collect(),
        )
    }
    pub fn curve_coordinates(
        &self,
        range: std::ops::Range<usize>,
        numeric_x: bool,
    ) -> Option<Vec<[f64; 2]>> {
        if let Some(xyz) = &self.xyz {
            return Some(
                xyz.get(range)?
                    .iter()
                    .map(|(_, [x, y, _])| [if numeric_x { *x } else { 0. }, *y])
                    .collect(),
            );
        }
        Some(
            self.points
                .get(range)?
                .iter()
                .map(|(index, [x, y])| [if numeric_x { *x } else { *index as f64 }, *y])
                .collect(),
        )
    }
    pub fn get(&self, index: usize) -> Option<Value> {
        if let Some(xyz) = &self.xyz {
            let &(source, [x, y, z]) = xyz.get(index)?;
            return Some(serde_json::json!({"x":x,"y":y,"z":z,"raw_y":y,"source_index":source}));
        }
        let &(source, [x, y]) = self.points.get(index)?;
        Some(
            serde_json::json!({"x":x,"y":y,"raw_y":y,"source_index":source,
            "row_identity":self.identities.get(source),"col_index":source,"x_label":x.to_string()}),
        )
    }

    pub fn axis_point(&self, index: usize) -> Option<(usize, [f64; 2])> {
        if let Some(xyz) = &self.xyz {
            let &(_, [x, y, _]) = xyz.get(index)?;
            return Some((0, [x, y]));
        }
        self.points.get(index).copied()
    }
}
