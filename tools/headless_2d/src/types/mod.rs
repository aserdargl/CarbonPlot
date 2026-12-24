//! Chart types built from [`Layer`]s.
//!
//! Every function returns a [`Plot`]: layers plus the axis settings that the
//! type needs. Combine plots by adding their layers to one chart, or write a
//! function of the same form for a new type.
use crate::{
    layer::{with_alpha, Mark, Polygon, Rgba},
    ChartOptions, Layer, MarkerStyle, Pen, Theme,
};

pub mod basic;
pub mod engineering;
pub mod general;
pub mod scene;
pub mod science;
pub mod stats;

/// Layers of one chart type and the axes they expect.
#[derive(Clone, Debug)]
pub struct Plot {
    pub layers: Vec<Layer<'static>>,
    /// Names at 0, 1, 2 and so on along X and Y.
    pub categories: [Option<Vec<String>>; 2],
    /// `false` for types that draw their own axes, such as a pie.
    pub axes: bool,
    pub equal_aspect: bool,
    /// Axis titles that apply when the chart has none.
    pub labels: [Option<String>; 2],
}

impl Default for Plot {
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            categories: [None, None],
            axes: true,
            equal_aspect: false,
            labels: [None, None],
        }
    }
}

pub type Built = Result<Plot, String>;

impl Plot {
    pub fn of(layers: Vec<Layer<'static>>) -> Self {
        Self {
            layers,
            ..Self::default()
        }
    }

    /// Round and other shapes without Cartesian axes.
    pub(crate) fn bare(layers: Vec<Layer<'static>>) -> Self {
        Self {
            layers,
            axes: false,
            equal_aspect: true,
            ..Self::default()
        }
    }

    /// Exchange X and Y. Fields cannot be turned.
    pub fn transposed(mut self) -> Built {
        let turn = |points: &mut Vec<[f64; 2]>| points.iter_mut().for_each(|p| p.swap(0, 1));
        for layer in &mut self.layers {
            for mark in &mut layer.marks {
                match mark {
                    Mark::Line { x, y, .. } | Mark::Markers { x, y, .. } => std::mem::swap(x, y),
                    Mark::Polygons(polygons) => {
                        polygons
                            .iter_mut()
                            .flat_map(|p| &mut p.rings)
                            .for_each(turn);
                    }
                    Mark::Segments { lines, .. } => {
                        lines.iter_mut().flatten().for_each(|p| p.swap(0, 1));
                    }
                    Mark::Errors { axis, .. }
                    | Mark::Rule { axis, .. }
                    | Mark::Span { axis, .. } => *axis = 1 - *axis,
                    Mark::Text(label) => label.at.swap(0, 1),
                    Mark::Field(_) => return Err("This chart type cannot be horizontal".into()),
                }
            }
            let turn = |[a, b, c, d]: [f64; 4]| [c, d, a, b];
            layer.bounds = layer.bounds.map(turn);
            layer.padding = turn(layer.padding);
        }
        self.categories.swap(0, 1);
        self.labels.swap(0, 1);
        Ok(self)
    }

    /// Hand the axis settings to `options`. Its own settings win.
    pub fn configure(&self, options: &mut ChartOptions) {
        let axes = [&mut options.x_axis, &mut options.y_axis];
        for (axis, names) in axes.into_iter().zip(&self.categories) {
            if axis.categories.is_none() {
                axis.categories.clone_from(names);
            }
        }
        let colored = self.layers.iter().any(|layer| {
            let field = layer.marks.iter().any(|m| matches!(m, Mark::Field(_)));
            field || layer.color_scale.is_some()
        });
        // A line at zero would cross the names or the colors.
        options.zero_line &= self.categories[1].is_none() && !colored;
        options.axes &= self.axes;
        options.equal_aspect |= self.equal_aspect;
        let titles = [&mut options.x_label, &mut options.y_label];
        for (title, own) in titles.into_iter().zip(&self.labels) {
            if let (true, Some(own)) = (title.is_empty(), own) {
                title.clone_from(own);
            }
        }
    }
}

/// Look of one series. Start with [`Style::themed`].
#[derive(Clone, Debug)]
pub struct Style {
    pub name: String,
    pub color: Rgba,
    pub width: f32,
    /// Dashes and gaps in multiples of the width.
    pub dash: Option<Vec<f64>>,
    /// Opacity of filled areas.
    pub fill_alpha: f64,
    pub marker: MarkerStyle,
}

impl Style {
    /// Automatic look of the series at `index`.
    pub fn themed(theme: &Theme, index: usize) -> Self {
        Self {
            name: String::new(),
            color: theme.color(index),
            width: theme.line_width,
            dash: None,
            fill_alpha: 0.3,
            marker: MarkerStyle {
                diameter: theme.marker_size,
                ..Default::default()
            },
        }
    }

    pub fn pen(&self) -> Pen {
        Pen::new(self.color, self.width).dashed(self.dash.clone())
    }

    pub fn fill(&self) -> Rgba {
        with_alpha(self.color, self.fill_alpha)
    }
}

/// How a [`Curve`] is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Line,
    Points,
    /// A line around a filled region.
    Area,
}

/// `N` equally long columns with a look.
pub struct Curve<'c, const N: usize> {
    pub data: [&'c [f64]; N],
    pub style: Style,
    pub shape: Shape,
}

impl<const N: usize> Curve<'_, N> {
    /// Layer over projected coordinates.
    pub(crate) fn layer(&self, x: Vec<f64>, y: Vec<f64>) -> Layer<'static> {
        let style = &self.style;
        let layer = match self.shape {
            Shape::Points => Layer::markers(x, y, style.marker, style.color),
            Shape::Line => Layer::line(x, y, style.pen()),
            Shape::Area => {
                let ring = x.iter().zip(&y).map(|(x, y)| [*x, *y]);
                let ring = ring.filter(|p| p.iter().all(|v| v.is_finite())).collect();
                let area = Polygon::filled(ring, style.fill());
                let mut layer = Layer::line(x, y, style.pen());
                layer.marks.insert(0, Mark::Polygons(vec![area]));
                layer
            }
        };
        layer.named(&style.name)
    }
}

/// Dash pattern of a name such as `dashed`.
pub fn dash_pattern(name: &str) -> Option<Option<Vec<f64>>> {
    Some(match name {
        "solid" | "-" => None,
        "dashed" | "--" => Some(vec![4., 2.5]),
        "dotted" | ":" => Some(vec![1., 2.]),
        "dashdot" | "-." => Some(vec![5., 2., 1., 2.]),
        "longdash" => Some(vec![8., 3.]),
        _ => return None,
    })
}

pub(crate) fn same_length(columns: &[&[f64]]) -> Result<usize, String> {
    let count = columns.first().map_or(0, |c| c.len());
    if columns.iter().any(|c| c.len() != count) {
        return Err("Expected equally sized columns".into());
    }
    if count == 0 {
        return Err("Expected at least one value".into());
    }
    Ok(count)
}

pub(crate) fn finite(values: &[f64]) -> Vec<f64> {
    values.iter().copied().filter(|v| v.is_finite()).collect()
}

pub(crate) fn sorted(values: &[f64]) -> Vec<f64> {
    let mut values = finite(values);
    values.sort_by(f64::total_cmp);
    values
}

/// Evenly spaced values that include both ends.
pub(crate) fn linspace(low: f64, high: f64, count: usize) -> impl Iterator<Item = f64> + Clone {
    let last = count.saturating_sub(1).max(1) as f64;
    (0..count).map(move |i| low + (high - low) * i as f64 / last)
}

/// Points on an arc from `from` to `to` in radians.
pub(crate) fn arc(
    [x, y]: [f64; 2],
    radius: f64,
    from: f64,
    to: f64,
) -> impl Iterator<Item = [f64; 2]> {
    let count = (((to - from).abs() / 0.03).ceil() as usize).clamp(2, 2000) + 1;
    linspace(from, to, count).map(move |t| [x + radius * t.cos(), y + radius * t.sin()])
}

/// Black or white, whichever reads better on `color`.
pub(crate) fn readable([r, g, b, _]: Rgba) -> Rgba {
    let linear = |v: u8| (f64::from(v) / 255.).powf(2.2);
    let luminance = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    if luminance > 0.28 {
        [17, 24, 39, 255]
    } else {
        [255; 4]
    }
}

/// Reproducible values from 0 to 1.
pub(crate) struct Noise(pub u64);

impl Noise {
    pub fn next(&mut self) -> f64 {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }
}
