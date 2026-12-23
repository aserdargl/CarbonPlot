//! Borrowed XY data. Convert to a full legacy snapshot only on demand.
use super::style::{AxisScale, SeriesStyle};
use crate::{
    distribution,
    error::{Axis, InputCode},
    Error, Result,
};

/// Chart form shared by every series in a request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlotKind {
    #[default]
    Line,
    Scatter,
    LineMarkers,
    Bar,
    ScatterFit,
    /// Quartile box with 1.5 IQR whiskers, one category per series. Uses Y only.
    Box,
    /// Kernel density outline, one category per series. Uses Y only.
    Violin,
    /// Automatic bins over the Y observations. Uses Y only.
    Histogram,
    /// One bar per series at the mean of Y.
    MeanBar,
    /// [`PlotKind::MeanBar`] with the sample standard deviation.
    MeanSd,
}

impl PlotKind {
    /// Y observations are summarized and X is ignored.
    pub fn is_summary(self) -> bool {
        self == Self::Histogram || self.is_categorical()
    }

    /// Each series occupies one named position on the X axis.
    pub fn is_categorical(self) -> bool {
        matches!(
            self,
            Self::Box | Self::Violin | Self::MeanBar | Self::MeanSd
        )
    }

    fn mode(self) -> i64 {
        match self {
            Self::Line => 0,
            Self::Scatter => 1,
            Self::LineMarkers => 2,
            Self::Bar => 3,
            Self::Box => 4,
            Self::Violin => 5,
            Self::Histogram => 6,
            Self::ScatterFit => 8,
            Self::MeanSd => 9,
            Self::MeanBar => 10,
        }
    }
}

/// Policy for NaN, infinite and off-scale samples.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MissingData {
    /// Fail with the first offending index.
    #[default]
    Reject,
    /// Break lines at the sample and leave it out of statistics.
    Gap,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlotConfig<'a> {
    pub title: &'a str,
    pub kind: PlotKind,
    /// Pin the lower X and Y bounds to zero. Applies to linear axes.
    pub zero_origin: [bool; 2],
    /// X and Y transforms. A category axis is always linear.
    pub scales: [AxisScale; 2],
    pub missing: MissingData,
}

/// One series. Fill optional fields with `..Default::default()`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SeriesEntry<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// Ignored, and may be empty, for kinds where [`PlotKind::is_summary`] holds.
    pub x: &'a [f64],
    pub y: &'a [f64],
    /// Symmetric X error per sample. NaN, infinite and negative values draw no bar.
    pub x_err: Option<&'a [f64]>,
    /// Symmetric Y error per sample, with the same rules as `x_err`.
    pub y_err: Option<&'a [f64]>,
    pub style: SeriesStyle,
}

impl<'a> SeriesEntry<'a> {
    pub(crate) fn error(&self, code: InputCode, axis: Option<Axis>, index: Option<usize>) -> Error {
        Error::Input {
            code,
            series: self.id.into(),
            axis,
            index,
        }
    }

    fn check_lengths(&self) -> Result<()> {
        if self.x.len() != self.y.len() {
            return Err(self.error(
                InputCode::LengthMismatch,
                None,
                Some(self.x.len().min(self.y.len())),
            ));
        }
        for (axis, errors) in [(Axis::X, self.x_err), (Axis::Y, self.y_err)] {
            if let Some(errors) = errors.filter(|errors| errors.len() != self.y.len()) {
                return Err(self.error(
                    InputCode::LengthMismatch,
                    Some(axis),
                    Some(errors.len().min(self.y.len())),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn validate(&self) -> Result<()> {
        self.check_lengths()?;
        self.check_samples(&[(Axis::X, self.x), (Axis::Y, self.y)], Default::default())
    }

    fn check_samples(&self, columns: &[(Axis, &[f64])], scales: [AxisScale; 2]) -> Result<()> {
        if self.y.is_empty() {
            return Err(self.error(InputCode::Empty, None, None));
        }
        for &(axis, column) in columns {
            if let Some(i) = column.iter().position(|v| !v.is_finite()) {
                return Err(self.error(InputCode::NonFinite, Some(axis), Some(i)));
            }
            let scale = scales[usize::from(axis == Axis::Y)];
            if scale != AxisScale::Log10 {
                continue; // Every finite value has a place.
            }
            if let Some(i) = column.iter().position(|&v| !scale.accepts(v)) {
                return Err(self.error(InputCode::OutsideScale, Some(axis), Some(i)));
            }
        }
        Ok(())
    }

    fn validate_for(&self, config: &PlotConfig<'_>) -> Result<()> {
        let summary = config.kind.is_summary();
        if !summary {
            self.check_lengths()?;
        }
        if config.missing == MissingData::Gap {
            return Ok(());
        }
        let [x, y] = config.scales;
        if config.kind == PlotKind::Histogram {
            // The observations lie along the X axis.
            self.check_samples(&[(Axis::Y, self.y)], [x, x])
        } else if summary {
            self.check_samples(&[(Axis::Y, self.y)], [y, y])
        } else {
            self.check_samples(&[(Axis::X, self.x), (Axis::Y, self.y)], [x, y])
        }
    }

    /// Drawable error extents of sample `i` as X and Y half-widths.
    pub fn errors_at(&self, i: usize) -> [Option<f64>; 2] {
        [self.x_err, self.y_err].map(|column| {
            column
                .and_then(|values| values.get(i).copied())
                .filter(|e| e.is_finite() && *e >= 0.)
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlotRequest<'a> {
    pub config: PlotConfig<'a>,
    pub entries: &'a [SeriesEntry<'a>],
}

/// Derived geometry in data units. Sample columns stay borrowed.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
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
    /// Box or violin around a category position.
    Distribution {
        /// Closed polygon.
        outline: Vec<[f64; 2]>,
        /// Whiskers, caps, median and mean marks.
        segments: Vec<[[f64; 2]; 2]>,
        position: f64,
        outliers: Vec<f64>,
    },
    /// `counts[i]` observations lie between `edges[i]` and `edges[i + 1]`.
    Histogram {
        edges: Vec<f64>,
        counts: Vec<usize>,
    },
    Mean {
        position: f64,
        width: f64,
        mean: f64,
        /// Sample standard deviation, present for [`PlotKind::MeanSd`].
        deviation: Option<f64>,
    },
}

#[derive(Debug)]
pub struct PlotResult<'a> {
    pub request: PlotRequest<'a>,
    /// X minimum, X maximum, Y minimum, Y maximum in data units.
    pub bounds: [f64; 4],
    geometry: Vec<SeriesGeometry>,
}

impl<'a> PlotResult<'a> {
    pub fn geometry(&self, index: usize) -> &SeriesGeometry {
        self.geometry.get(index).unwrap_or(&SeriesGeometry::Samples)
    }

    /// Series names in axis order when each series is one X category.
    pub fn categories(&self) -> Option<Vec<&'a str>> {
        self.request
            .config
            .kind
            .is_categorical()
            .then(|| self.request.entries.iter().map(|e| e.name).collect())
    }

    /// Effective X and Y transforms.
    pub fn scales(&self) -> [AxisScale; 2] {
        self.request.scales()
    }
}

#[derive(Clone, Copy)]
struct Span([f64; 2]);

impl Span {
    const EMPTY: Self = Self([f64::INFINITY, f64::NEG_INFINITY]);

    fn of(values: &[f64]) -> Self {
        let mut span = Self::EMPTY;
        values.iter().for_each(|&v| span.add(v));
        span
    }

    fn add(&mut self, v: f64) {
        self.0 = [self.0[0].min(v), self.0[1].max(v)];
    }

    fn is_empty(self) -> bool {
        self.0[0] > self.0[1]
    }
}

impl<'a> PlotRequest<'a> {
    fn scales(&self) -> [AxisScale; 2] {
        let [x, y] = self.config.scales;
        if self.config.kind.is_categorical() {
            [AxisScale::Linear, y]
        } else {
            [x, y]
        }
    }

    fn derive(&self, index: usize) -> Result<SeriesGeometry> {
        let entry = &self.entries[index];
        let scales = self.scales();
        let kind = self.config.kind;
        let gaps = self.config.missing == MissingData::Gap;
        let position = index as f64;
        let usable = |(x, y): (&f64, &f64)| {
            (scales[0].accepts(*x) && scales[1].accepts(*y)).then_some((*x, *y))
        };
        let observations = || -> Vec<f64> {
            // Only the category charts put the observations on the Y axis.
            let scale = scales[usize::from(kind.is_categorical())];
            let values = entry.y.iter().copied();
            values.filter(|&v| scale.accepts(v)).collect()
        };
        Ok(match kind {
            PlotKind::Line | PlotKind::Scatter | PlotKind::LineMarkers => SeriesGeometry::Samples,
            PlotKind::Bar => SeriesGeometry::Bar {
                // Rejecting requests are already finite and need no filter.
                width: if gaps {
                    super::column_width(entry.x.iter().copied().filter(|v| v.is_finite()))
                } else {
                    super::column_width(entry.x.iter().copied())
                },
            },
            PlotKind::ScatterFit => {
                // Evenly spaced on the axis, so a logarithmic one has no long chords.
                let between = |lo: f64, hi: f64, t: f64| match scales[0] {
                    AxisScale::Linear => crate::numeric::lerp(lo, hi, t),
                    scale => scale
                        .invert(crate::numeric::lerp(
                            scale.transform(lo),
                            scale.transform(hi),
                            t,
                        ))
                        .clamp(lo, hi),
                };
                let fit = if gaps {
                    let (x, y): (Vec<_>, Vec<_>) =
                        entry.x.iter().zip(entry.y).filter_map(usable).unzip();
                    super::fit_at(&x, &y, between)
                } else {
                    super::fit_at(entry.x, entry.y, between)
                };
                let (x, y) = fit
                    .unwrap_or_default()
                    .into_iter()
                    .flatten()
                    .map(|[x, y]| (x, y))
                    .unzip();
                SeriesGeometry::Fit { x, y }
            }
            PlotKind::Box | PlotKind::Violin => {
                let values = observations();
                if values.is_empty() {
                    return Ok(SeriesGeometry::Samples);
                }
                let shape =
                    distribution::geometry(values, kind == PlotKind::Violin, self.entries.len())?;
                let place = |(x, y): (f64, f64)| [x + position, y];
                SeriesGeometry::Distribution {
                    outline: shape.outline.into_iter().map(place).collect(),
                    segments: shape
                        .segments
                        .chunks(3)
                        .map(|pair| [place(pair[0]), place(pair[1])])
                        .collect(),
                    position,
                    outliers: if kind == PlotKind::Box {
                        shape.outliers
                    } else {
                        Vec::new()
                    },
                }
            }
            PlotKind::Histogram => {
                let values = observations();
                if values.is_empty() {
                    return Ok(SeriesGeometry::Samples);
                }
                let (edges, counts) = scaled_histogram(&values, scales[0]);
                if counts.is_empty() {
                    return Err(entry.error(InputCode::InvalidSpan, Some(Axis::X), None));
                }
                SeriesGeometry::Histogram { edges, counts }
            }
            PlotKind::MeanBar | PlotKind::MeanSd => {
                let values = observations();
                if values.is_empty() {
                    return Ok(SeriesGeometry::Samples);
                }
                let (mean, deviation) = super::mean_deviation(&values);
                SeriesGeometry::Mean {
                    position,
                    width: 0.75,
                    mean,
                    deviation: (kind == PlotKind::MeanSd).then_some(deviation),
                }
            }
        })
    }

    fn extend(&self, index: usize, geometry: &SeriesGeometry, bounds: &mut [Span; 2]) {
        let entry = &self.entries[index];
        let scales = self.scales();
        // Derived extents such as a bar's zero baseline may not exist on a
        // logarithmic axis. Finite overflow still reaches the span check.
        let mut add = |axis: usize, v: f64| {
            if scales[axis] != AxisScale::Log10 || v > 0. {
                bounds[axis].add(v);
            }
        };
        match geometry {
            SeriesGeometry::Distribution {
                segments, outliers, ..
            } => {
                for &[_, y] in segments.iter().flatten() {
                    add(1, y);
                }
                for &y in outliers {
                    add(1, y);
                }
            }
            SeriesGeometry::Histogram { edges, counts } => {
                add(1, 0.);
                for (edge, &count) in edges.windows(2).zip(counts) {
                    for x in scaled_histogram_bar(edge, scales[0]) {
                        add(0, x);
                    }
                    add(1, count as f64);
                }
            }
            SeriesGeometry::Mean {
                mean, deviation, ..
            } => {
                add(1, 0.);
                add(1, *mean);
                if let Some(sd) = deviation {
                    add(1, mean - sd);
                    add(1, mean + sd);
                }
            }
            _ if self.config.kind.is_summary() => {}
            _ => {
                let half = match geometry {
                    SeriesGeometry::Bar { width } => {
                        add(1, 0.);
                        width / 2.
                    }
                    _ => 0.,
                };
                let errors = entry.x_err.is_some() || entry.y_err.is_some();
                // Validated columns need no per-sample tests, only their extremes.
                let plain = self.config.missing == MissingData::Reject
                    && !errors
                    && (half == 0. || scales[0] == AxisScale::Linear);
                if plain {
                    let [low, high] = Span::of(entry.x).0;
                    add(0, low - half);
                    add(0, high + half);
                    for y in Span::of(entry.y).0 {
                        add(1, y);
                    }
                }
                let samples = if plain { 0 } else { entry.x.len() };
                for (i, (&x, &y)) in entry.x.iter().zip(entry.y).enumerate().take(samples) {
                    if !scales[0].accepts(x) || !scales[1].accepts(y) {
                        continue;
                    }
                    // A wide bar's left side may not exist on a logarithmic axis.
                    add(0, x);
                    add(0, x - half);
                    add(0, x + half);
                    add(1, y);
                    if errors {
                        for (axis, (v, e)) in [x, y].into_iter().zip(entry.errors_at(i)).enumerate()
                        {
                            if let Some(e) = e {
                                add(axis, v - e);
                                add(axis, v + e);
                            }
                        }
                    }
                }
                if let SeriesGeometry::Fit { y, .. } = geometry {
                    for &v in y {
                        add(1, if v.is_finite() { v } else { f64::INFINITY });
                    }
                }
            }
        }
    }

    /// Compute display bounds and derived geometry without copying XY samples.
    pub fn prepare(self) -> Result<PlotResult<'a>> {
        let empty = || Error::Input {
            code: InputCode::Empty,
            series: String::new(),
            axis: None,
            index: None,
        };
        if self.entries.is_empty() {
            return Err(empty());
        }
        let scales = self.scales();
        for scale in scales {
            scale.validate()?;
        }
        for e in self.entries {
            e.validate_for(&self.config)?;
        }
        let mut geometry = Vec::with_capacity(self.entries.len());
        let mut spans = [Span::EMPTY; 2];
        for (index, e) in self.entries.iter().enumerate() {
            let derived = self.derive(index)?;
            self.extend(index, &derived, &mut spans);
            geometry.push(derived);
            for (span, axis) in spans.iter().zip([Axis::X, Axis::Y]) {
                if !span.is_empty() && !(span.0[1] - span.0[0]).is_finite() {
                    return Err(e.error(InputCode::InvalidSpan, Some(axis), None));
                }
            }
        }
        if spans[1].is_empty() {
            return Err(empty());
        }
        if scales[1] == AxisScale::Log10
            && matches!(
                self.config.kind,
                PlotKind::Bar | PlotKind::Histogram | PlotKind::MeanBar | PlotKind::MeanSd
            )
        {
            // Bars rise from the lower edge here, so the shortest needs headroom.
            spans[1].0[0] /= 2.;
        }
        let mut bounds = [0.; 4];
        for (i, axis) in [Axis::X, Axis::Y].into_iter().enumerate() {
            let [lo, hi] = spans[i].0;
            let [a, b] = if i == 0 && self.config.kind.is_categorical() {
                [-0.5, self.entries.len() as f64 - 0.5]
            } else if scales[i] == AxisScale::Linear {
                super::tight_range(lo, hi, self.config.zero_origin[i])
            } else if lo == hi && scales[i] == AxisScale::Log10 {
                [lo / 2., hi * 2.]
            } else {
                super::tight_range(lo, hi, false)
            };
            if !(b - a).is_finite() || a >= b || !scales[i].accepts(a) {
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
    ///
    /// The snapshot always describes linear axes. It carries colors without
    /// their alpha channel and has no error bars on [`PlotKind::Bar`].
    pub fn snapshot(self) -> Result<serde_json::Value> {
        use serde_json::json;
        self.prepare()?;
        let summary = self.config.kind.is_summary();
        let has_errors = |e: &SeriesEntry<'_>| e.x_err.is_some() || e.y_err.is_some();
        let entries: Vec<_> = self
            .entries
            .iter()
            .map(|e| {
                let x = if summary { e.y } else { e.x };
                let mut entry = json!({"id":e.id,"name":e.name,"kind":"series","x":x,"y":e.y,"style":e.style.json()});
                if has_errors(e) {
                    entry["force_error_bars"] = json!(true);
                    entry["x_err"] = json!(e.x_err);
                    entry["y_err"] = json!(e.y_err);
                }
                entry
            })
            .collect();
        super::prepare(
            &json!({"config":{"title":self.config.title,"plot_type":self.config.kind.mode(),"zero_origin":self.config.zero_origin[0],"zero_origin_y":self.config.zero_origin[1]},"entries":entries}),
        )
    }
}

/// Bins of equal width on the axis: equal ratios on a logarithmic one.
fn scaled_histogram(values: &[f64], scale: AxisScale) -> (Vec<f64>, Vec<usize>) {
    if scale == AxisScale::Linear {
        return super::histogram(values);
    }
    let placed: Vec<_> = values.iter().map(|&v| scale.transform(v)).collect();
    let (mut edges, counts) = super::histogram(&placed);
    for edge in &mut edges {
        *edge = scale.invert(*edge);
    }
    (edges, counts)
}

/// Drawn left and right sides of one histogram bin, leaving a 10% gap. NaN
/// unless `edges` holds the two edges.
pub fn histogram_bar(edges: &[f64]) -> [f64; 2] {
    let &[low, high] = edges else {
        return [f64::NAN; 2];
    };
    let center = (low + high) * 0.5;
    let half = (high - low) * 0.9 / 2.;
    [center - half, center + half]
}

/// As [`histogram_bar`], with the gap measured on the axis. Data units.
pub fn scaled_histogram_bar(edges: &[f64], scale: AxisScale) -> [f64; 2] {
    match (scale, edges) {
        (AxisScale::Linear, _) => histogram_bar(edges),
        (_, &[low, high]) => histogram_bar(&[scale.transform(low), scale.transform(high)])
            .map(|side| scale.invert(side)),
        _ => [f64::NAN; 2],
    }
}
