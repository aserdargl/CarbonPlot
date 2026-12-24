//! Drawing primitives in data coordinates.
//!
//! Every chart type beyond the borrowed core plots is a [`Layer`]: a few
//! [`Mark`]s and a legend name. PNG, SVG and PDF output, panning, logarithmic
//! and inverted axes and legend placement work on marks, so a new chart type
//! only has to produce them.
use crate::{
    chart::{FrameTarget, Space},
    field::FieldLayer,
    text::Font,
    MarkerStyle,
};
use carbonplot_core::paint::mapped;
use rayon::prelude::*;
use std::{borrow::Cow, sync::Arc};
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Pixmap, Rect, Transform};

/// Unpremultiplied RGBA.
pub type Rgba = [u8; 4];

/// Replace the opacity of `color`, with `alpha` from 0 to 1.
pub fn with_alpha([r, g, b, a]: Rgba, alpha: f64) -> Rgba {
    [r, g, b, (f64::from(a) * alpha.clamp(0., 1.)).round() as u8]
}

/// Pen of a line. The width is in logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    pub color: Rgba,
    pub width: f32,
    /// Lengths of dashes and gaps in multiples of the width.
    pub dash: Option<Vec<f64>>,
}

impl Pen {
    pub fn new(color: Rgba, width: f32) -> Self {
        Self {
            color,
            width,
            dash: None,
        }
    }

    pub fn dashed(mut self, dash: Option<Vec<f64>>) -> Self {
        self.dash = dash;
        self
    }

    fn is_valid(&self) -> bool {
        let dash = self.dash.as_ref();
        self.width.is_finite()
            && self.width > 0.
            && dash.is_none_or(|d| {
                !d.is_empty()
                    && d.len().is_multiple_of(2)
                    && d.iter().all(|v| v.is_finite() && *v > 0.)
            })
    }
}

/// Closed rings that share one fill. A ring inside another with the opposite
/// orientation cuts a hole.
#[derive(Clone, Debug)]
pub struct Polygon {
    pub rings: Vec<Vec<[f64; 2]>>,
    pub fill: Option<Rgba>,
    pub outline: Option<Pen>,
}

impl Polygon {
    pub fn filled(ring: Vec<[f64; 2]>, color: Rgba) -> Self {
        Self {
            rings: vec![ring],
            fill: Some(color),
            outline: None,
        }
    }

    /// Fill that touches its neighbors without antialiasing seams.
    pub fn seamless(ring: Vec<[f64; 2]>, color: Rgba) -> Self {
        Self {
            outline: Some(Pen::new(color, 0.6)),
            ..Self::filled(ring, color)
        }
    }

    pub fn outlined(mut self, pen: Pen) -> Self {
        self.outline = Some(pen);
        self
    }

    /// Corners of the rectangle between `x` and `y` limits.
    pub fn rect([x0, x1]: [f64; 2], [y0, y1]: [f64; 2], color: Rgba) -> Self {
        Self::filled(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], color)
    }
}

/// A label at a data position.
#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    pub at: [f64; 2],
    /// `at` counts from 0 to 1 across the plot, from its lower left corner.
    pub fraction: bool,
    /// Size in points. The tick label size applies when unset.
    pub size: Option<f32>,
    /// The theme's text color applies when unset.
    pub color: Option<Rgba>,
    /// The part of the text left of and above `at`, from 0 to 1.
    pub anchor: [f32; 2],
    /// Counterclockwise degrees.
    pub rotation: f32,
    /// Shift right and down in logical pixels.
    pub offset: [f64; 2],
    pub background: Option<Rgba>,
}

impl Label {
    pub fn new(text: impl Into<String>, at: [f64; 2]) -> Self {
        Self {
            text: text.into(),
            at,
            fraction: false,
            size: None,
            color: None,
            anchor: [0.5, 0.5],
            rotation: 0.,
            offset: [0.; 2],
            background: None,
        }
    }

    pub fn anchored(mut self, anchor: [f32; 2]) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn shifted(mut self, offset: [f64; 2]) -> Self {
        self.offset = offset;
        self
    }

    pub fn colored(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    pub fn sized(mut self, points: f32) -> Self {
        self.size = Some(points);
        self
    }
}

/// One drawing primitive. Coordinates are data values unless noted.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Mark<'a> {
    /// A polyline. Non-finite samples break it.
    Line {
        x: Cow<'a, [f64]>,
        y: Cow<'a, [f64]>,
        pen: Pen,
    },
    Markers {
        x: Cow<'a, [f64]>,
        y: Cow<'a, [f64]>,
        style: MarkerStyle,
        color: Rgba,
        /// One color per sample.
        colors: Option<Vec<Rgba>>,
        /// One diameter in logical pixels per sample.
        sizes: Option<Vec<f32>>,
    },
    Polygons(Vec<Polygon>),
    /// Straight segments, with heads at their ends for arrows.
    Segments {
        lines: Vec<[[f64; 2]; 2]>,
        pen: Pen,
        /// One color per segment.
        colors: Option<Vec<Rgba>>,
        arrow: Option<Arrow>,
    },
    /// Capped bars along `axis`, each as position across, low end, high end.
    Errors {
        axis: usize,
        bars: Vec<[f64; 3]>,
        pen: Pen,
        cap: f32,
    },
    Text(Label),
    /// A line across the whole plot at `value` on `axis`.
    Rule {
        axis: usize,
        value: f64,
        pen: Pen,
        /// Shown at the right or upper end.
        text: Option<String>,
    },
    /// A band across the whole plot between two values on `axis`.
    Span {
        axis: usize,
        range: [f64; 2],
        color: Rgba,
    },
    Field(Arc<FieldLayer>),
}

/// The head of an arrow, in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub length: f32,
    /// Room between the tip and the end of the segment, such as for a node.
    pub gap: f32,
}

impl Arrow {
    pub fn new(length: f32) -> Self {
        Self { length, gap: 0. }
    }
}

/// Colors from low to high over a value range, shown as a color bar.
#[derive(Clone, Debug)]
pub struct ColorScale {
    pub colors: Vec<[u8; 3]>,
    pub limits: [f64; 2],
}

impl ColorScale {
    /// Limits default to the finite range of `values`.
    pub fn over(
        values: &[f64],
        limits: Option<[f64; 2]>,
        colors: Vec<[u8; 3]>,
    ) -> Result<Self, &'static str> {
        let [low, high] = limits
            .or_else(|| range(values.iter().copied()))
            .ok_or("Expected at least one finite color value")?;
        if colors.is_empty() || !(high - low).is_finite() || low > high {
            return Err("Expected colors and finite, increasing color limits");
        }
        let limits = if low == high {
            let padding = low.abs().max(1.) * 0.05;
            [low - padding, high + padding]
        } else {
            [low, high]
        };
        Ok(Self { colors, limits })
    }

    pub fn color(&self, value: f64) -> Rgba {
        if !value.is_finite() {
            return [0; 4];
        }
        let [low, high] = self.limits;
        let [r, g, b] = crate::field::sample(&self.colors, (value - low) / (high - low));
        [r, g, b, 255]
    }
}

/// Smallest and largest finite value.
pub fn range(values: impl IntoIterator<Item = f64>) -> Option<[f64; 2]> {
    let values = values.into_iter().filter(|v| v.is_finite());
    values.fold(None, |range, v| match range {
        None => Some([v, v]),
        Some([low, high]) => Some([low.min(v), high.max(v)]),
    })
}

/// One chart element with at most one legend entry.
#[derive(Clone, Debug, Default)]
pub struct Layer<'a> {
    /// Legend text. Unnamed layers have no legend entry.
    pub name: Option<String>,
    pub marks: Vec<Mark<'a>>,
    /// Measure Y on the right axis.
    pub secondary: bool,
    /// Layers draw in increasing order. The series of a core plot are at 0.
    pub order: i32,
    /// Extent in data units that replaces the extent of the marks.
    pub bounds: Option<[f64; 4]>,
    /// Extra room at the left, right, bottom and top as parts of the extent.
    pub padding: [f64; 4],
    pub color_scale: Option<ColorScale>,
}

impl<'a> Layer<'a> {
    pub fn new(marks: Vec<Mark<'a>>) -> Self {
        Self {
            marks,
            ..Self::default()
        }
    }

    pub fn line(x: impl Into<Cow<'a, [f64]>>, y: impl Into<Cow<'a, [f64]>>, pen: Pen) -> Self {
        let (x, y) = (x.into(), y.into());
        Self::new(vec![Mark::Line { x, y, pen }])
    }

    pub fn markers(
        x: impl Into<Cow<'a, [f64]>>,
        y: impl Into<Cow<'a, [f64]>>,
        style: MarkerStyle,
        color: Rgba,
    ) -> Self {
        Self::new(vec![Mark::Markers {
            x: x.into(),
            y: y.into(),
            style,
            color,
            colors: None,
            sizes: None,
        }])
        .padded([0.04; 4])
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.name = (!name.is_empty()).then_some(name);
        self
    }

    pub fn ordered(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    pub fn padded(mut self, padding: [f64; 4]) -> Self {
        self.padding = padding;
        self
    }

    pub fn bounded(mut self, bounds: [f64; 4]) -> Self {
        self.bounds = Some(bounds);
        self
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        const LENGTHS: &str = "Expected equally sized columns";
        const PEN: &str = "Expected a positive line width and pairs of positive dash lengths";
        for mark in &self.marks {
            match mark {
                Mark::Line { x, y, pen } => {
                    if x.len() != y.len() {
                        return Err(LENGTHS);
                    }
                    if !pen.is_valid() {
                        return Err(PEN);
                    }
                }
                Mark::Markers {
                    x,
                    y,
                    style,
                    colors,
                    sizes,
                    ..
                } => {
                    let count = x.len();
                    if y.len() != count
                        || colors.as_ref().is_some_and(|c| c.len() != count)
                        || sizes.as_ref().is_some_and(|s| s.len() != count)
                    {
                        return Err(LENGTHS);
                    }
                    if style.path().is_none() {
                        return Err("Invalid marker dimensions");
                    }
                }
                Mark::Polygons(polygons) => {
                    let mut pens = polygons.iter().filter_map(|p| p.outline.as_ref());
                    if !pens.all(Pen::is_valid) {
                        return Err(PEN);
                    }
                }
                Mark::Segments {
                    lines, pen, colors, ..
                } => {
                    if colors.as_ref().is_some_and(|c| c.len() != lines.len()) {
                        return Err(LENGTHS);
                    }
                    if !pen.is_valid() {
                        return Err(PEN);
                    }
                }
                Mark::Errors { axis, pen, .. } | Mark::Rule { axis, pen, .. } => {
                    if *axis > 1 || !pen.is_valid() {
                        return Err(PEN);
                    }
                }
                Mark::Span { axis, .. } if *axis > 1 => return Err("Expected axis 0 or 1"),
                Mark::Text(label) if !label.at.iter().all(|v| v.is_finite()) => {
                    return Err("Expected a finite text position")
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Extent on the transformed axes. Values without a place are left out.
    pub(crate) fn extent(&self, space: &Space) -> Option<[f64; 4]> {
        let mut spans = [None::<[f64; 2]>; 2];
        let mut add = |axis: usize, v: f64| {
            let scale = space.scales[axis];
            if !scale.accepts(v) {
                return;
            }
            let v = scale.transform(v);
            let span = spans[axis].get_or_insert([v, v]);
            *span = [span[0].min(v), span[1].max(v)];
        };
        if let Some([x0, x1, y0, y1]) = self.bounds {
            for (axis, v) in [(0, x0), (0, x1), (1, y0), (1, y1)] {
                add(axis, v);
            }
        } else {
            for mark in &self.marks {
                match mark {
                    Mark::Line { x, y, .. } | Mark::Markers { x, y, .. } => {
                        for (&x, &y) in x.iter().zip(y.iter()) {
                            if space.scales[0].accepts(x) && space.scales[1].accepts(y) {
                                add(0, x);
                                add(1, y);
                            }
                        }
                    }
                    Mark::Polygons(polygons) => {
                        for &[x, y] in polygons.iter().flat_map(|p| &p.rings).flatten() {
                            add(0, x);
                            add(1, y);
                        }
                    }
                    Mark::Segments { lines, .. } => {
                        for &[x, y] in lines.iter().flatten() {
                            add(0, x);
                            add(1, y);
                        }
                    }
                    Mark::Errors { axis, bars, .. } => {
                        for &[across, low, high] in bars {
                            if across.is_finite() {
                                add(1 - axis, across);
                                add(*axis, low);
                                add(*axis, high);
                            }
                        }
                    }
                    Mark::Text(label) if !label.fraction => {
                        add(0, label.at[0]);
                        add(1, label.at[1]);
                    }
                    Mark::Field(field) => {
                        let [x0, x1, y0, y1] = field.bounds();
                        for (axis, v) in [(0, x0), (0, x1), (1, y0), (1, y1)] {
                            add(axis, v);
                        }
                    }
                    // Marks across the plot adapt to the view.
                    Mark::Text(_) | Mark::Rule { .. } | Mark::Span { .. } => {}
                }
            }
        }
        let [x, y] = [spans[0]?, spans[1]?];
        let [left, right, bottom, top] = self.padding;
        let [w, h] = [x[1] - x[0], y[1] - y[0]];
        Some([
            x[0] - w * left,
            x[1] + w * right,
            y[0] - h * bottom,
            y[1] + h * top,
        ])
    }
}

/// Draws the marks of a layer inside the plot.
pub(crate) struct Painter<'f, 'p, 'a> {
    pub space: Space,
    pub font: &'p Font<'a>,
    /// Text color and default text size in logical pixels.
    pub ink: Rgba,
    pub text_size: f32,
    pub pixels_per_point: f32,
    pub target: &'f mut FrameTarget,
    pub simplify: bool,
}

const ERROR: &str = "Could not project a mark";

fn finite(p: [f64; 2]) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() < 1e7)
}

impl Painter<'_, '_, '_> {
    pub fn layer(&mut self, layer: &Layer<'_>) -> Result<(), &'static str> {
        for mark in &layer.marks {
            self.mark(mark)?;
        }
        Ok(())
    }

    fn mark(&mut self, mark: &Mark<'_>) -> Result<(), &'static str> {
        let space = self.space;
        let plot = space.plot;
        match mark {
            Mark::Line { x, y, pen } => self.line(x, y, pen),
            Mark::Markers {
                x,
                y,
                style,
                color,
                colors,
                sizes,
            } => self.markers([x, y], *style, *color, colors.as_deref(), sizes.as_deref()),
            Mark::Polygons(polygons) => {
                for polygon in polygons {
                    self.polygon(polygon);
                }
                Ok(())
            }
            Mark::Segments {
                lines,
                pen,
                colors,
                arrow,
            } => {
                self.segments(lines, pen, colors.as_deref(), *arrow);
                Ok(())
            }
            Mark::Errors {
                axis,
                bars,
                pen,
                cap,
            } => {
                let mut path = PathBuilder::new();
                for &[across, low, high] in bars {
                    let place = |v: f64| {
                        if *axis == 0 {
                            space.place(v, across)
                        } else {
                            space.place(across, v)
                        }
                    };
                    let [a, b] = [place(low), place(high)];
                    if !finite(a) || !finite(b) {
                        continue;
                    }
                    push_line(&mut path, a, b);
                    for (end, value) in [(a, low), (b, high)] {
                        // An end below a logarithmic axis has no cap.
                        if space.scales[*axis].accepts(value) {
                            let (mut from, mut to) = (end, end);
                            from[1 - axis] -= f64::from(*cap);
                            to[1 - axis] += f64::from(*cap);
                            push_line(&mut path, from, to);
                        }
                    }
                }
                self.stroke(path, pen);
                Ok(())
            }
            Mark::Text(label) => {
                self.label(label);
                Ok(())
            }
            Mark::Rule {
                axis,
                value,
                pen,
                text,
            } => {
                let at = space.place(*value, *value)[*axis];
                let [low, high] = if *axis == 0 {
                    [plot.left(), plot.right()]
                } else {
                    [plot.top(), plot.bottom()]
                }
                .map(f64::from);
                if at.is_finite() && (low..=high).contains(&at) {
                    let mut path = PathBuilder::new();
                    let [from, to] = if *axis == 0 {
                        [[at, plot.top().into()], [at, plot.bottom().into()]]
                    } else {
                        [[plot.left().into(), at], [plot.right().into(), at]]
                    };
                    push_line(&mut path, from, to);
                    self.stroke(path, pen);
                    if let Some(text) = text {
                        let across = (at - low) / (high - low);
                        // Above the right end, or right of the upper end.
                        let (at, anchor, shift) = if *axis == 0 {
                            ([across, 1.], [0., 0.], [4., 3.])
                        } else {
                            ([1., 1. - across], [1., 1.], [-4., -2.])
                        };
                        let mut label = Label::new(text, at).anchored(anchor).shifted(shift);
                        label.fraction = true;
                        label.color = Some(pen.color);
                        self.label(&label);
                    }
                }
                Ok(())
            }
            Mark::Span { axis, range, color } => {
                let [a, b] = range.map(|v| space.place(v, v)[*axis] as f32);
                let (low, high) = (a.min(b), a.max(b));
                let rect = if *axis == 0 {
                    let [l, r] = [low, high].map(|v| v.clamp(plot.left(), plot.right()));
                    Rect::from_ltrb(l, plot.top(), r, plot.bottom())
                } else {
                    let [t, b] = [low, high].map(|v| v.clamp(plot.top(), plot.bottom()));
                    Rect::from_ltrb(plot.left(), t, plot.right(), b)
                };
                if let Some(rect) = rect {
                    self.fill(&PathBuilder::from_rect(rect), *color);
                }
                Ok(())
            }
            Mark::Field(field) => field.paint(self.target, &space),
        }
    }

    fn fill(&mut self, path: &Path, color: Rgba) {
        let space = self.space;
        self.target
            .fill(path, color, space.plot, space.scale, space.antialias);
    }

    fn stroke(&mut self, path: PathBuilder, pen: &Pen) {
        let space = self.space;
        if let Some(path) = path.finish() {
            self.target
                .stroke_pen(path, pen, space.plot, space.scale, space.antialias);
        }
    }

    fn line(&mut self, x: &[f64], y: &[f64], pen: &Pen) -> Result<(), &'static str> {
        let space = self.space;
        let columns = space.display(x, y);
        let (x, y) = columns.as_ref().map_or((x, y), |[x, y]| (x, y));
        let ordered = x.windows(2).all(|p| p[0] <= p[1]) && x.iter().all(|v| v.is_finite());
        let reduced = (self.simplify && ordered && space.is_forward())
            .then(|| self.reduce(x, y))
            .flatten();
        let (x, y) = reduced.as_ref().map_or((x, y), |[x, y]| (x, y));
        if pen.dash.is_none() {
            return self.target.data_line(
                x,
                y,
                space.line_view(pen.color, pen.width),
                ordered && space.is_forward(),
                f64::from(space.scale),
            );
        }
        let mut path = PathBuilder::new();
        let mut connected = false;
        for (&x, &y) in x.iter().zip(y) {
            let [px, py] = mapped(x, y, space.domain, space.geometry);
            if !(finite([px, py])) {
                connected = false;
                continue;
            }
            if connected {
                path.line_to(px as f32, py as f32);
            } else {
                path.move_to(px as f32, py as f32);
            }
            connected = true;
        }
        self.stroke(path, pen);
        Ok(())
    }

    /// The first, lowest, highest and last sample per column of pixels.
    /// They cover the same pixels as all samples do. Raster output draws every
    /// sample until their number becomes noticeable.
    fn reduce(&self, x: &[f64], y: &[f64]) -> Option<[Vec<f64>; 2]> {
        let space = &self.space;
        let raster = matches!(self.target, FrameTarget::Raster(_));
        if raster && x.len() < 50_000 {
            return None;
        }
        // Vector files can be magnified, so they keep four times the detail.
        let scale = if raster { f64::from(space.scale) } else { 4. };
        reduce_columns(x, y, space.domain, space.geometry[2] * scale)
    }

    fn markers(
        &mut self,
        [x, y]: [&[f64]; 2],
        style: MarkerStyle,
        color: Rgba,
        colors: Option<&[Rgba]>,
        sizes: Option<&[f32]>,
    ) -> Result<(), &'static str> {
        let space = self.space;
        let path = style.path().ok_or("Invalid marker dimensions")?;
        let place = |i: usize| {
            let p = space.place(x[i], y[i]);
            let on_axis = space.scales[0].accepts(x[i]) && space.scales[1].accepts(y[i]);
            (on_axis && finite(p)).then(|| p.map(|v| v as f32))
        };
        if colors.is_none() && sizes.is_none() {
            if let FrameTarget::Raster(image) = self.target {
                if self.simplify && x.len() >= STAMPED && style.outline.is_none() {
                    let done = stamp_markers(image, x.len(), &place, &path, color, &space);
                    return done.ok_or("Invalid marker clip dimensions");
                }
            }
            let points = (0..x.len()).filter_map(place);
            // Coinciding opaque markers add nothing to the picture.
            let points: Vec<_> = if self.simplify && x.len() > 20_000 && color[3] == 255 {
                distinct(points, space.plot, space.scale)
            } else {
                points.collect()
            };
            return self.target.markers(
                points.into_iter(),
                &path,
                style,
                color,
                Some(space.plot),
                space.scale,
                space.antialias,
            );
        }
        for i in 0..x.len() {
            let Some([px, py]) = place(i) else { continue };
            let color = colors.map_or(color, |c| c[i]);
            let factor = sizes.map_or(1., |s| s[i] / style.diameter);
            if color[3] == 0 || !(factor.is_finite() && factor > 0.) {
                continue;
            }
            let placement = Transform::from_scale(factor, factor).post_translate(px, py);
            let Some(path) = path.clone().transform(placement) else {
                continue;
            };
            self.fill(&path, color);
            if let Some(outline) = style.outline {
                let pen = Pen::new(outline, style.outline_width);
                self.target
                    .stroke_pen(path, &pen, space.plot, space.scale, space.antialias);
            }
        }
        Ok(())
    }

    fn polygon(&mut self, polygon: &Polygon) {
        let space = self.space;
        let mut path = PathBuilder::new();
        for ring in &polygon.rings {
            let points: Vec<_> = ring.iter().map(|&[x, y]| space.place(x, y)).collect();
            if points.len() >= 3 && points.iter().all(|p| finite(*p)) {
                crate::chart::push_polygon(&mut path, &points);
            }
        }
        let Some(path) = path.finish() else { return };
        if let Some(color) = polygon.fill {
            self.fill(&path, color);
        }
        if let Some(pen) = &polygon.outline {
            self.target
                .stroke_pen(path, pen, space.plot, space.scale, space.antialias);
        }
    }

    fn segments(
        &mut self,
        lines: &[[[f64; 2]; 2]],
        pen: &Pen,
        colors: Option<&[Rgba]>,
        arrow: Option<Arrow>,
    ) {
        let space = self.space;
        let mut start = 0;
        while start < lines.len() {
            let color = colors.map_or(pen.color, |c| c[start]);
            let end = colors.map_or(lines.len(), |c| {
                start + c[start..].iter().take_while(|v| **v == color).count()
            });
            let mut path = PathBuilder::new();
            let mut heads = PathBuilder::new();
            for &[from, to] in &lines[start..end] {
                let [from, mut to] = [from, to].map(|[x, y]| space.place(x, y));
                if !finite(from) || !finite(to) {
                    continue;
                }
                let delta = [to[0] - from[0], to[1] - from[1]];
                let length = delta[0].hypot(delta[1]);
                if let Some(arrow) = arrow.filter(|_| length > 0.) {
                    let [ux, uy] = delta.map(|v| v / length);
                    let gap = f64::from(arrow.gap * space.scale).min(length);
                    to = [to[0] - ux * gap, to[1] - uy * gap];
                    let size = f64::from(arrow.length).min(length - gap);
                    let base = [to[0] - ux * size, to[1] - uy * size];
                    let half = size * 0.38;
                    crate::chart::push_polygon(
                        &mut heads,
                        &[
                            to,
                            [base[0] - uy * half, base[1] + ux * half],
                            [base[0] + uy * half, base[1] - ux * half],
                        ],
                    );
                    // The shaft ends inside the head and does not blunt its tip.
                    to = [to[0] - ux * size * 0.8, to[1] - uy * size * 0.8];
                }
                push_line(&mut path, from, to);
            }
            let pen = Pen {
                color,
                ..pen.clone()
            };
            self.stroke(path, &pen);
            if let Some(heads) = heads.finish() {
                self.fill(&heads, color);
            }
            start = end;
        }
    }

    fn label(&mut self, label: &Label) {
        let space = self.space;
        let plot = space.plot;
        let [mut x, mut y] = if label.fraction {
            [
                f64::from(plot.left()) + label.at[0] * f64::from(plot.width()),
                f64::from(plot.bottom()) - label.at[1] * f64::from(plot.height()),
            ]
        } else {
            let p = space.place(label.at[0], label.at[1]);
            let [l, t, r, b] = [plot.left(), plot.top(), plot.right(), plot.bottom()];
            let inside = (f64::from(l) - 0.5..=f64::from(r) + 0.5).contains(&p[0])
                && (f64::from(t) - 0.5..=f64::from(b) + 0.5).contains(&p[1]);
            if !inside {
                return;
            }
            p
        };
        x += label.offset[0];
        y += label.offset[1];
        let size = label
            .size
            .map_or(self.text_size, |points| points * self.pixels_per_point);
        if !(size.is_finite() && size > 0.) {
            return;
        }
        self.target.place_text(
            self.font,
            &label.text,
            [x, y],
            size,
            label.color.unwrap_or(self.ink),
            label.anchor,
            label.rotation,
            label.background,
            space.scale,
        );
    }
}

fn push_line(path: &mut PathBuilder, a: [f64; 2], b: [f64; 2]) {
    path.move_to(a[0] as f32, a[1] as f32);
    path.line_to(b[0] as f32, b[1] as f32);
}

/// Points without another one in the same quarter device pixel.
fn distinct(points: impl Iterator<Item = [f32; 2]>, plot: Rect, scale: f32) -> Vec<[f32; 2]> {
    let step = 4. * scale;
    let margin = 40.;
    let columns = ((plot.width() + 2. * margin) * step) as usize + 1;
    let rows = ((plot.height() + 2. * margin) * step) as usize + 1;
    let mut seen = vec![0_u64; (columns * rows).div_ceil(64)];
    points
        .filter(|&[x, y]| {
            let column = (x - plot.left() + margin) * step;
            let row = (y - plot.top() + margin) * step;
            if column < 0. || row < 0. || column as usize >= columns || row as usize >= rows {
                return false;
            }
            let bit = row as usize * columns + column as usize;
            let word = &mut seen[bit / 64];
            let new = *word & (1 << (bit % 64)) == 0;
            *word |= 1 << (bit % 64);
            new
        })
        .collect()
}

/// Number of markers from which [`stamp_markers`] draws them.
const STAMPED: usize = 2_000;

/// Draw many equal markers by copying small pictures of one marker at steps of
/// an eighth pixel. All share one color, so the light that passes through them
/// multiplies up first and the color is blended once.
fn stamp_markers(
    image: &mut Pixmap,
    count: usize,
    place: &(impl Fn(usize) -> Option<[f32; 2]> + Sync),
    path: &Path,
    color: Rgba,
    space: &Space,
) -> Option<()> {
    const STEPS: usize = 8;
    /// Keeps positions left of and above the image positive.
    const OFFSET: i64 = 1 << 12;
    let scale = space.scale;
    let bounds = path.bounds();
    let origin = [bounds.left(), bounds.top()].map(|v| (v * scale).floor() - 1.);
    let side = |low: f32, high: f32| ((high * scale).ceil() - low) as usize + 2;
    // Whole groups of eight pixels run through vector instructions.
    let w = side(origin[0], bounds.right()).next_multiple_of(8);
    let h = side(origin[1], bounds.bottom());
    let mut stamps = Vec::with_capacity(STEPS * STEPS);
    for step in 0..STEPS * STEPS {
        let shift = [step % STEPS, step / STEPS].map(|v| v as f32 / STEPS as f32);
        let mut stamp = Mask::new(w as u32, h as u32)?;
        let place = Transform::from_scale(scale, scale)
            .post_translate(shift[0] - origin[0], shift[1] - origin[1]);
        stamp.fill_path(path, FillRule::Winding, space.antialias, place);
        // The part of the light that stops, of 65535.
        let stop = stamp.data().iter().map(|coverage| {
            let hidden = u32::from(*coverage) * u32::from(color[3]);
            (hidden * 65_535 / 65_025) as u16
        });
        stamps.push(stop.collect::<Vec<_>>());
    }

    // Room around the plot spares a bounds check per row.
    let plot = space.plot;
    let left = (plot.left() * scale).floor() as i64 - w as i64;
    let top = (plot.top() * scale).floor() as i64 - h as i64;
    let columns = ((plot.right() * scale).ceil() as i64 - left) as usize + w;
    let rows = ((plot.bottom() * scale).ceil() as i64 - top) as usize + h;
    let limits = [(left, columns - w), (top, rows - h)];
    let stamp_range = |range: std::ops::Range<usize>| {
        let mut light = vec![u16::MAX; columns * rows];
        for point in range.filter_map(place) {
            let at = |axis: usize| {
                // Truncation equals rounding down for the positive numbers here.
                let (low, most) = limits[axis];
                let steps = point[axis] * scale * STEPS as f32 + 0.5 + OFFSET as f32;
                let steps = steps as i64;
                let cell = steps / STEPS as i64 - OFFSET / STEPS as i64;
                let cell = cell + origin[axis] as i64 - low;
                let inside = steps > 0 && (0..=most as i64).contains(&cell);
                inside.then_some((cell as usize, steps as usize % STEPS))
            };
            let (Some((x, dx)), Some((y, dy))) = (at(0), at(1)) else {
                continue;
            };
            let stamp = &stamps[dy * STEPS + dx];
            let target = light[y * columns + x..].chunks_mut(columns);
            for (target, stamp) in target.zip(stamp.chunks_exact(w)) {
                let target = target[..w].as_chunks_mut::<8>().0.iter_mut();
                for (light, stop) in target.zip(stamp.as_chunks::<8>().0) {
                    for (light, stop) in light.iter_mut().zip(stop) {
                        *light -= ((u32::from(*light) * u32::from(*stop)) >> 16) as u16;
                    }
                }
            }
        }
        light
    };
    // The split depends on the data alone, so every computer draws the same.
    let parts = (count / 100_000).clamp(1, 8);
    let ranges = (0..parts).into_par_iter();
    let light = ranges
        .map(|i| stamp_range(count * i / parts..count * (i + 1) / parts))
        .reduce_with(|mut a, b| {
            for (a, b) in a.iter_mut().zip(b) {
                *a = (u32::from(*a) * u32::from(b) / 65_535) as u16;
            }
            a
        })?;

    let mut clip = Mask::new(image.width(), image.height())?;
    clip.fill_path(
        &PathBuilder::from_rect(plot),
        FillRule::Winding,
        space.antialias,
        Transform::from_scale(scale, scale),
    );
    let width = image.width() as usize;
    let source = [color[0], color[1], color[2], 255].map(u32::from);
    let clip_rows = clip.data().chunks_exact(width);
    let pixel_rows = image.data_mut().chunks_exact_mut(width * 4);
    let rows = pixel_rows.zip(clip_rows).enumerate();
    for (y, (pixels, clip)) in rows.skip(top.max(0) as usize) {
        let Some(row) = light.chunks_exact(columns).nth((y as i64 - top) as usize) else {
            break;
        };
        let pixels = pixels.as_chunks_mut::<4>().0.iter_mut().zip(clip);
        for (x, (pixel, clip)) in pixels.enumerate().skip(left.max(0) as usize) {
            let Some(light) = row.get((x as i64 - left) as usize) else {
                break;
            };
            let cover = (65_535 - u32::from(*light)) * u32::from(*clip) / 255;
            if cover == 0 {
                continue;
            }
            for (channel, source) in pixel.iter_mut().zip(source) {
                let mixed = source * cover + u32::from(*channel) * (65_535 - cover);
                *channel = ((mixed + 32_767) / 65_535) as u8;
            }
        }
    }
    Some(())
}

/// See [`Painter::reduce`]. `None` means the line is already sparse enough.
pub(crate) fn reduce_columns(
    x: &[f64],
    y: &[f64],
    domain: [f64; 4],
    columns: f64,
) -> Option<[Vec<f64>; 2]> {
    let columns = columns.ceil().max(1.);
    let width = (domain[1] - domain[0]) / columns;
    let start = x.partition_point(|&v| v < domain[0]).saturating_sub(1);
    let end = (x.partition_point(|&v| v <= domain[1]) + 1).min(x.len());
    if (end - start) as f64 <= columns * 8. {
        return None;
    }
    // Rows that belong to each column. Rows are in the order of X.
    let mut edges = vec![start];
    for column in 0..=columns as usize {
        let edge = domain[0] + width * column as f64;
        let from = edges[edges.len() - 1];
        let to = from + x[from..end].partition_point(|v| *v < edge);
        if to > from {
            edges.push(to);
        }
    }
    if edges[edges.len() - 1] < end {
        edges.push(end);
    }
    let mut kept = Vec::with_capacity(edges.len() * 4);
    for edge in edges.windows(2) {
        let (mut i, end) = (edge[0], edge[1]);
        while i < end {
            let mut stop = end;
            let mut span = extremes(&y[i..end]);
            if span.is_none() {
                let gap = y[i..end].iter().position(|v| !v.is_finite());
                stop = gap.map_or(end, |n| i + n);
                span = extremes(&y[i..stop]);
            }
            if let Some([low, high]) = span {
                let (low, high) = (i + low, i + high);
                for row in [i, low.min(high), low.max(high), stop - 1] {
                    if kept.last() != Some(&row) {
                        kept.push(row);
                    }
                }
            }
            if stop < end {
                // The row of the gap.
                kept.push(stop);
            }
            i = stop + 1;
        }
    }
    let xs = kept.iter().map(|&i| x[i]).collect();
    let ys = kept.iter().map(|&i| y[i]).collect();
    Some([xs, ys])
}

/// Places of the lowest and highest value, or `None` without values or with a
/// gap among them.
fn extremes(values: &[f64]) -> Option<[usize; 2]> {
    let mut low = [f64::INFINITY; 4];
    let mut high = [f64::NEG_INFINITY; 4];
    // Stays zero unless a value is not finite.
    let mut gap = [0.; 4];
    let (groups, rest) = values.as_chunks::<4>();
    let mut last = [*values.first()?; 4];
    last[..rest.len()].copy_from_slice(rest);
    for group in groups.iter().chain([&last]) {
        for (i, v) in group.iter().enumerate() {
            low[i] = if *v < low[i] { *v } else { low[i] };
            high[i] = if *v > high[i] { *v } else { high[i] };
            gap[i] += v * 0.;
        }
    }
    if gap.iter().sum::<f64>() != 0. {
        return None;
    }
    let low = low.into_iter().fold(f64::INFINITY, f64::min);
    let high = high.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let place = |wanted: f64| values.iter().position(|v| *v == wanted);
    Some([place(low)?, place(high)?])
}

/// What the legend shows for a layer.
#[derive(Clone, Debug, Default)]
pub(crate) struct Swatch {
    pub line: Option<Pen>,
    pub fill: Option<Rgba>,
    pub marker: Option<(MarkerStyle, Rgba)>,
}

impl Layer<'_> {
    pub(crate) fn swatch(&self) -> Swatch {
        let mut swatch = Swatch::default();
        for mark in &self.marks {
            match mark {
                Mark::Line { pen, .. } | Mark::Rule { pen, .. } | Mark::Segments { pen, .. } => {
                    swatch.line.get_or_insert_with(|| pen.clone());
                }
                Mark::Markers {
                    style,
                    color,
                    colors,
                    ..
                } => {
                    let color = colors.as_ref().and_then(|c| c.first()).unwrap_or(color);
                    swatch.marker.get_or_insert((*style, *color));
                }
                Mark::Polygons(polygons) => {
                    if let Some(polygon) = polygons.first() {
                        if swatch.fill.is_none() {
                            swatch.fill = polygon.fill;
                        }
                        if polygon.fill.is_none() && swatch.line.is_none() {
                            swatch.line.clone_from(&polygon.outline);
                        }
                    }
                }
                Mark::Span { color, .. } => {
                    swatch.fill.get_or_insert(*color);
                }
                _ => {}
            }
        }
        swatch
    }
}

pub(crate) fn projected(value: [f64; 2]) -> Result<[f64; 2], &'static str> {
    finite(value).then_some(value).ok_or(ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduction_keeps_extremes_gaps_and_ends() {
        let x: Vec<_> = (0..100_000).map(f64::from).collect();
        let mut y: Vec<_> = x.iter().map(|v| (v / 700.).sin()).collect();
        y[41_234] = 50.;
        y[70_000] = f64::NAN;
        let [xs, ys] = reduce_columns(&x, &y, [0., 99_999., -1., 50.], 2000.).unwrap();
        assert!(xs.len() < 10_000 && xs.len() == ys.len());
        assert!(ys.contains(&50.));
        assert_eq!(ys.iter().filter(|v| v.is_nan()).count(), 1);
        assert_eq!((xs[0], xs[xs.len() - 1]), (0., 99_999.));
        assert!(xs.windows(2).all(|p| p[0] <= p[1]));
        assert!(reduce_columns(&x[..100], &y[..100], [0., 99., -1., 1.], 2000.).is_none());
    }

    #[test]
    fn color_scale_covers_constant_and_missing_values() {
        let scale = ColorScale::over(&[3., f64::NAN, 3.], None, vec![[0; 3], [200; 3]]).unwrap();
        assert_eq!(scale.color(3.), [100, 100, 100, 255]);
        assert_eq!(scale.color(f64::NAN), [0; 4]);
        assert!(ColorScale::over(&[f64::NAN], None, vec![[0; 3]]).is_err());
    }

    /// Mean and largest difference per channel of two ways to draw a layer.
    fn difference(layer: &Layer<'static>) -> [f64; 2] {
        let draw = |simplify| {
            let options = crate::ChartOptions {
                simplify,
                ..Default::default()
            };
            let chart =
                crate::Chart::from_layers(vec![layer.clone()], crate::SANS, &options).unwrap();
            chart.render(None).unwrap()
        };
        let [a, b] = [draw(true), draw(false)];
        let gaps = a.data().iter().zip(b.data()).map(|(a, b)| a.abs_diff(*b));
        let largest = gaps.clone().max().unwrap();
        [
            gaps.map(f64::from).sum::<f64>() / a.data().len() as f64,
            f64::from(largest),
        ]
    }

    fn noise(count: usize) -> Vec<f64> {
        let mut state = 7_u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as f64 / (1_u64 << 31) as f64
        };
        (0..count).map(|_| next()).collect()
    }

    #[test]
    fn many_markers_and_long_lines_look_like_single_ones() {
        let values = noise(8_000);
        let (x, y) = values.split_at(4_000);
        for color in [[37, 99, 235, 255], [200, 30, 30, 60]] {
            let style = MarkerStyle::default();
            let layer = Layer::markers(x.to_vec(), y.to_vec(), style, color);
            let [mean, largest] = difference(&layer);
            // An eighth pixel moves the edge of a marker by that share of a step.
            assert!(mean < 1.5 && largest < 60., "{mean} {largest}");
        }
        let y = noise(60_000);
        let x: Vec<_> = (0..y.len()).map(|v| v as f64).collect();
        let line = Layer::line(x, y, Pen::new([37, 99, 235, 255], 1.5));
        let [mean, _] = difference(&line);
        assert!(mean < 1.5, "{mean}");
    }
}
