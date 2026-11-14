// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_coordinates.rs:1-142
// Source file SHA-256: 2f8cd6847e47904caae98bcf4f781b042e038797a885c3797b46b77ecf206ebe
//! Settled 2D coordinates shared by annotation, picking and persistence adapters.
//! Domains are in axis space (log10 for logarithmic axes); inputs are raw data.
use serde::Deserialize;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};

pub fn new_identity() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "carbon-{:x}-{:x}-{:x}",
        std::process::id(),
        time,
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

#[derive(Clone, Deserialize)]
pub struct Projection {
    pub rect: [f64; 4],
    pub domain: [f64; 4],
    #[serde(default)]
    pub log_x: bool,
    #[serde(default)]
    pub log_y: bool,
    #[serde(default)]
    pub reverse_x: bool,
    #[serde(default)]
    pub reverse_y: bool,
    #[serde(default)]
    pub y_break: Option<Break>,
}

#[derive(Clone, Deserialize)]
pub struct Break {
    pub start: f64,
    pub end: f64,
    pub lower_fraction: f64,
    pub gap_fraction: f64,
}

impl Projection {
    pub fn validate(&self) -> Result<(), crate::Error> {
        let [_, _, w, h] = self.rect;
        let [x0, x1, y0, y1] = self.domain;
        if !self
            .rect
            .iter()
            .chain(self.domain.iter())
            .all(|v| v.is_finite())
            || w <= 0.0
            || h <= 0.0
            || x1 <= x0
            || y1 <= y0
            || !(x1 - x0).is_finite()
            || !(y1 - y0).is_finite()
        {
            return Err(crate::Error::Coordinates(
                "Invalid CarbonPlot coordinate domain or viewport.".into(),
            ));
        }
        if let Some(b) = &self.y_break {
            if self.log_y
                || ![b.start, b.end, b.lower_fraction, b.gap_fraction]
                    .iter()
                    .all(|v| v.is_finite())
                || !(y0 < b.start && b.start < b.end && b.end < y1)
                || b.lower_fraction <= 0.0
                || b.gap_fraction <= 0.0
                || b.lower_fraction + b.gap_fraction >= 1.0
            {
                return Err(crate::Error::Coordinates(
                    "Invalid CarbonPlot axis break.".into(),
                ));
            }
        }
        Ok(())
    }

    pub fn map(&self, point: [f64; 2], from_screen: bool) -> Option<[f64; 2]> {
        if !point.iter().all(|v| v.is_finite()) {
            return None;
        }
        let [left, top, width, height] = self.rect;
        let [x0, x1, y0, y1] = self.domain;
        let [mut x, mut y] = point;
        if from_screen {
            x = (x - left) / width;
            y = 1.0 - (y - top) / height;
            if self.reverse_x {
                x = 1.0 - x;
            }
            if self.reverse_y {
                y = 1.0 - y;
            }
            x = x0 + x * (x1 - x0);
            y = if let Some(b) = &self.y_break {
                let upper = b.lower_fraction + b.gap_fraction;
                if y > b.lower_fraction && y < upper {
                    return None;
                }
                if y <= b.lower_fraction {
                    y0 + y / b.lower_fraction * (b.start - y0)
                } else {
                    b.end + (y - upper) / (1.0 - upper) * (y1 - b.end)
                }
            } else {
                y0 + y * (y1 - y0)
            };
            if self.log_x {
                x = 10_f64.powf(x);
            }
            if self.log_y {
                y = 10_f64.powf(y);
            }
        } else {
            if self.log_x {
                if x <= 0.0 {
                    return None;
                }
                x = x.log10();
            }
            if self.log_y {
                if y <= 0.0 {
                    return None;
                }
                y = y.log10();
            }
            x = (x - x0) / (x1 - x0);
            y = if let Some(b) = &self.y_break {
                if y > b.start && y < b.end {
                    return None;
                }
                if y <= b.start {
                    b.lower_fraction * (y - y0) / (b.start - y0)
                } else {
                    b.lower_fraction
                        + b.gap_fraction
                        + (1.0 - b.lower_fraction - b.gap_fraction) * (y - b.end) / (y1 - b.end)
                }
            } else {
                (y - y0) / (y1 - y0)
            };
            if self.reverse_x {
                x = 1.0 - x;
            }
            if self.reverse_y {
                y = 1.0 - y;
            }
            x = left + x * width;
            y = top + (1.0 - y) * height;
        }
        (x.is_finite() && y.is_finite()).then_some([x, y])
    }
}

pub fn series_identity(graph: &str, series: &Value) -> String {
    // Source bindings, never display names or list positions, identify a series.
    let binding = if let Some(id) = series
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    {
        Value::from(id)
    } else {
        let mut binding = serde_json::Map::new();
        for key in ["x_sheet", "y_sheet", "x_range", "y_range", "pivot"] {
            if let Some(value) = series.get(key) {
                binding.insert(key.into(), value.clone());
            }
        }
        Value::Object(binding)
    };
    serde_json::json!([graph, binding]).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversible_log_reverse_and_large_origins() {
        for logarithmic in [false, true] {
            for reverse in [false, true] {
                let p = Projection {
                    rect: [40., 20., 600., 400.],
                    domain: if logarithmic {
                        [0., 6., 0., 9.]
                    } else {
                        [1e9, 1e9 + 10., -30., 60.]
                    },
                    log_x: logarithmic,
                    log_y: logarithmic,
                    reverse_x: reverse,
                    reverse_y: reverse,
                    y_break: None,
                };
                p.validate().unwrap();
                let xy = if logarithmic {
                    [100., 10000.]
                } else {
                    [1e9 + 3., 12.]
                };
                let back = p.map(p.map(xy, false).unwrap(), true).unwrap();
                for i in 0..2 {
                    assert!((back[i] - xy[i]).abs() <= xy[i].abs().max(1.) * 1e-12);
                }
            }
        }
    }
    #[test]
    fn broken_axis_rejects_gap_in_both_directions() {
        let p: Projection = serde_json::from_value(serde_json::json!({"rect":[0,0,100,100],"domain":[0,10,0,100],"y_break":{"start":10,"end":90,"lower_fraction":0.45,"gap_fraction":0.1}})).unwrap();
        p.validate().unwrap();
        assert!(p.map([5., 50.], false).is_none());
        assert!(p.map([50., 50.], true).is_none());
        for y in [0., 5., 10., 90., 95., 100.] {
            let xy = [3., y];
            let back = p.map(p.map(xy, false).unwrap(), true).unwrap();
            assert!((back[1] - y).abs() < 1e-10);
        }
    }
    #[test]
    fn identity_survives_rename() {
        let a = serde_json::json!({"name":"A","x_sheet":"sheet1","x_range":[0,0,2,0],"y_range":[0,1,2,1]});
        let mut b = a.clone();
        b["name"] = Value::from("Renamed");
        assert_eq!(series_identity("plot1", &a), series_identity("plot1", &b));
        assert_ne!(series_identity("plot1", &a), series_identity("plot2", &a));
    }
}
