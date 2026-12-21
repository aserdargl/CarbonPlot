//! Borrowed, finite XY data. Convert to a full legacy snapshot only on demand.
use crate::{
    error::{Axis, InputCode},
    Error, Result,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlotKind {
    #[default]
    Line,
    Scatter,
    LineMarkers,
    Bar,
    ScatterFit,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlotConfig<'a> {
    pub title: &'a str,
    pub kind: PlotKind,
    pub zero_origin: [bool; 2],
}

#[derive(Debug, Clone, Copy)]
pub struct SeriesEntry<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub x: &'a [f64],
    pub y: &'a [f64],
}

impl SeriesEntry<'_> {
    pub(crate) fn error(&self, code: InputCode, axis: Option<Axis>, index: Option<usize>) -> Error {
        Error::Input {
            code,
            series: self.id.into(),
            axis,
            index,
        }
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if self.x.len() != self.y.len() {
            return Err(self.error(
                InputCode::LengthMismatch,
                None,
                Some(self.x.len().min(self.y.len())),
            ));
        }
        if self.x.is_empty() {
            return Err(self.error(InputCode::Empty, None, None));
        }
        for (axis, column) in [(Axis::X, self.x), (Axis::Y, self.y)] {
            if let Some(i) = column.iter().position(|v| !v.is_finite()) {
                return Err(self.error(InputCode::NonFinite, Some(axis), Some(i)));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlotRequest<'a> {
    pub config: PlotConfig<'a>,
    pub entries: &'a [SeriesEntry<'a>],
}

/// Derived geometry only. Sample columns stay borrowed.
#[derive(Debug, Clone, Default)]
pub enum SeriesGeometry {
    #[default]
    Samples,
    Bar {
        width: f64,
    },
    Fit {
        x: Vec<f64>,
        y: Vec<f64>,
    },
}

#[derive(Debug)]
pub struct PlotResult<'a> {
    pub request: PlotRequest<'a>,
    /// X minimum, X maximum, Y minimum, Y maximum.
    pub bounds: [f64; 4],
    geometry: Vec<SeriesGeometry>,
}

impl PlotResult<'_> {
    pub fn geometry(&self, index: usize) -> &SeriesGeometry {
        self.geometry.get(index).unwrap_or(&SeriesGeometry::Samples)
    }
}

impl<'a> PlotRequest<'a> {
    /// Compute display bounds without allocating or serializing sample columns.
    pub fn prepare(self) -> Result<PlotResult<'a>> {
        if self.entries.is_empty() {
            return Err(Error::Input {
                code: InputCode::Empty,
                series: String::new(),
                axis: None,
                index: None,
            });
        }
        let mut bounds = [0.; 4];
        for e in self.entries {
            e.validate()?;
        }
        let mut geometry = Vec::new();
        for e in self.entries {
            match self.config.kind {
                PlotKind::Bar => geometry.push(SeriesGeometry::Bar {
                    width: super::column_width(e.x.iter().copied()),
                }),
                PlotKind::ScatterFit => {
                    let (x, y) = super::fit(e.x, e.y)
                        .unwrap_or_default()
                        .into_iter()
                        .flatten()
                        .map(|[x, y]| (x, y))
                        .unzip();
                    geometry.push(SeriesGeometry::Fit { x, y });
                }
                _ => break,
            }
        }
        for (i, axis) in [Axis::X, Axis::Y].into_iter().enumerate() {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for (index, e) in self.entries.iter().enumerate() {
                let mut a = f64::INFINITY;
                let mut b = f64::NEG_INFINITY;
                for &v in if i == 0 { e.x } else { e.y } {
                    a = a.min(v);
                    b = b.max(v);
                }
                match geometry.get(index) {
                    Some(SeriesGeometry::Bar { width }) if i == 0 => {
                        a -= width / 2.;
                        b += width / 2.;
                    }
                    Some(SeriesGeometry::Bar { .. }) => {
                        a = a.min(0.);
                        b = b.max(0.);
                    }
                    Some(SeriesGeometry::Fit { y, .. }) if i == 1 => {
                        for &v in y {
                            if !v.is_finite() {
                                return Err(e.error(InputCode::InvalidSpan, Some(axis), None));
                            }
                            a = a.min(v);
                            b = b.max(v);
                        }
                    }
                    _ => {}
                }
                lo = lo.min(a);
                hi = hi.max(b);

                if !(hi - lo).is_finite() {
                    return Err(e.error(InputCode::InvalidSpan, Some(axis), None));
                }
            }
            let [a, b] = super::tight_range(lo, hi, self.config.zero_origin[i]);
            if !(b - a).is_finite() || a >= b {
                return Err(self.entries[0].error(InputCode::InvalidSpan, Some(axis), None));
            }
            bounds[2 * i] = a;
            bounds[2 * i + 1] = b;
        }
        Ok(PlotResult {
            request: self,
            geometry,
            bounds,
        })
    }

    /// Materialize the legacy snapshot, including per-point hit metadata.
    pub fn snapshot(self) -> Result<serde_json::Value> {
        use serde_json::json;
        self.prepare()?;
        let mode = match self.config.kind {
            PlotKind::Line => 0,
            PlotKind::Scatter => 1,
            PlotKind::LineMarkers => 2,
            PlotKind::Bar => 3,
            PlotKind::ScatterFit => 8,
        };
        let entries: Vec<_> = self
            .entries
            .iter()
            .map(|e| json!({"id":e.id,"name":e.name,"kind":"series","x":e.x,"y":e.y,"style":{}}))
            .collect();
        super::prepare(
            &json!({"config":{"title":self.config.title,"plot_type":mode,"zero_origin":self.config.zero_origin[0],"zero_origin_y":self.config.zero_origin[1]},"entries":entries}),
        )
    }
}
