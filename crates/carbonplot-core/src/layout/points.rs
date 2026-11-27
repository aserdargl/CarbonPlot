use serde_json::Value;
use std::sync::Arc;

pub type IndexedXyz = (usize, [f64; 3]);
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
        let points = x.zip(y).zip(z)
            .enumerate()
            .filter_map(|(source, ((x, y), z))| {
                Some((source, [x.as_f64()?, y.as_f64()?, z.as_f64()?]))
            })
            .collect::<Vec<_>>();
        Self { points: Vec::new(), identities: Vec::new(), xyz: Some(points.into()) }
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
}
