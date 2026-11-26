use serde_json::Value;
#[derive(Clone, Debug)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_transport.rs:14-32
// Source file SHA-256: d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037
pub struct OwnedPoints {
    points: Vec<(usize, [f64; 2])>,
    identities: Vec<Value>,
}
impl OwnedPoints {
    pub fn from_ordered_line(entry: &Value, line: &[[f64; 2]]) -> Self {
        Self {
            points: line.iter().copied().enumerate().collect(),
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
            identities: entry["indices"].as_array().cloned().unwrap_or_default(),
        }
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<Value> {
        let &(source, [x, y]) = self.points.get(index)?;
        Some(
            serde_json::json!({"x":x,"y":y,"raw_y":y,"source_index":source,
            "row_identity":self.identities.get(source),"col_index":source,"x_label":x.to_string()}),
        )
    }
}
