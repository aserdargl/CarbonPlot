//! Heatmap and contour layers over the shared chart frame.
use crate::chart::{push_polygon, Colorbar, FrameTarget, Space};
use crate::layer::{Layer, Mark, Pen};
use crate::vector::StrokeStyle;
use crate::{Chart, ChartOptions};
use carbonplot_core::{
    field::{Contours, Field},
    Error,
};
use std::{collections::HashMap, sync::Arc};
use tiny_skia::{PathBuilder, Rect};

const LINE: [u8; 4] = [255, 255, 255, 170];
/// Light to dark single-hue ramp.
const RAMP: [[u8; 3]; 7] = [
    [204, 227, 253],
    [157, 200, 247],
    [106, 171, 241],
    [51, 140, 237],
    [35, 112, 205],
    [23, 87, 172],
    [14, 61, 126],
];

#[derive(Clone, Debug, Default, PartialEq)]
pub enum FieldStyle {
    /// One flat cell per sample.
    #[default]
    Heatmap,
    /// Filled contours with separating lines and the given number of bands.
    Contour(usize),
    /// Filled contours between these increasing values, which also span the
    /// color bar. Charts with the same levels share one color scale.
    Levels(Vec<f64>),
}

#[derive(Clone, Debug)]
pub struct FieldOptions {
    pub style: FieldStyle,
    /// Colors from low to high, interpolated in between.
    pub colors: Vec<[u8; 3]>,
    /// Values at the ends of the color scale. Contours use their levels.
    pub limits: Option<[f64; 2]>,
}

impl Default for FieldOptions {
    fn default() -> Self {
        Self {
            style: FieldStyle::Heatmap,
            colors: RAMP.to_vec(),
            limits: None,
        }
    }
}

#[derive(Clone, Debug)]
enum Content {
    Cells {
        x: Vec<f64>,
        y: Vec<f64>,
        colors: Vec<Option<[u8; 3]>>,
        values: Vec<f64>,
    },
    Bands(Contours),
}

/// Colored cells or contour bands. Made by [`Layer::field`].
#[derive(Clone, Debug)]
pub struct FieldLayer {
    content: Content,
    stops: Vec<[u8; 3]>,
    limits: [f64; 2],
    bounds: [f64; 4],
}

/// Fine color bar steps for a continuous ramp.
pub(crate) fn ramp_steps(stops: &[[u8; 3]]) -> Vec<([f64; 2], [u8; 4])> {
    let step = |i: i32| {
        let [from, to] = [i, i + 1].map(|v| f64::from(v) / 128.);
        ([from, to], opaque(sample(stops, (from + to) / 2.)))
    };
    (0..128).map(step).collect()
}

/// Color at `position` from 0 to 1 along evenly spaced `stops`.
pub fn sample(stops: &[[u8; 3]], position: f64) -> [u8; 3] {
    let scaled = position.clamp(0., 1.) * (stops.len() - 1) as f64;
    let index = (scaled as usize).min(stops.len().saturating_sub(2));
    let (a, b) = (stops[index], stops[(index + 1).min(stops.len() - 1)]);
    let t = scaled - index as f64;
    std::array::from_fn(|i| (f64::from(a[i]) * (1. - t) + f64::from(b[i]) * t).round() as u8)
}

fn opaque([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 255]
}

impl<'a> Chart<'a> {
    /// Draw a prepared scalar field with a color bar.
    ///
    /// Missing samples show the chart background. Vector output holds one
    /// rectangle per run of equal cells, so very large heatmaps suit PNG better.
    pub fn from_field(
        field: &Field<'_>,
        font: &'a [u8],
        options: &ChartOptions,
        style: &FieldOptions,
    ) -> Result<Self, &'static str> {
        Self::from_layers([Layer::field(field, style)?], font, options)
    }
}

impl Layer<'_> {
    /// A heatmap or filled contours, drawn below other layers.
    pub fn field(field: &Field<'_>, style: &FieldOptions) -> Result<Self, &'static str> {
        if style.colors.is_empty() {
            return Err("Expected at least one color");
        }
        let mut limits = field.range;
        let (bounds, content) = match &style.style {
            FieldStyle::Heatmap => {
                limits = style.limits.unwrap_or(limits);
                if !(limits[1] - limits[0]).is_finite() || limits[0] > limits[1] {
                    return Err("Expected finite, increasing color limits");
                }
                let span = limits[1] - limits[0];
                let color = |&v: &f64| {
                    v.is_finite().then(|| {
                        let position = if span > 0. {
                            (v - limits[0]) / span
                        } else {
                            0.5
                        };
                        sample(&style.colors, position)
                    })
                };
                let cells = Content::Cells {
                    x: field.x_edges.clone(),
                    y: field.y_edges.clone(),
                    colors: field.request.z.iter().map(color).collect(),
                    values: field.request.z.to_vec(),
                };
                (field.cell_bounds(), cells)
            }
            FieldStyle::Contour(_) | FieldStyle::Levels(_) => {
                let contours = match &style.style {
                    FieldStyle::Levels(levels) => field.contours_at(levels.clone()),
                    FieldStyle::Contour(bands) => field.contours(*bands),
                    FieldStyle::Heatmap => unreachable!(),
                };
                let contours = contours.map_err(|error| match error {
                    Error::Axes(text) if text.contains("polygons") => {
                        "The contours need too many polygons. Use fewer levels or a coarser grid"
                    }
                    Error::Axes(_) => "Expected 1 to 256 bands or 2 to 257 increasing levels",
                    _ => "Contours need a grid of at least 2 by 2",
                })?;
                limits = [
                    contours.levels[0],
                    contours.levels[contours.levels.len() - 1],
                ];
                (field.center_bounds(), Content::Bands(contours))
            }
        };
        if limits[0] == limits[1] {
            let padding = limits[0].abs().max(1.) * 0.05;
            limits = [limits[0] - padding, limits[1] + padding];
        }
        let field = FieldLayer {
            content,
            stops: style.colors.clone(),
            limits,
            bounds,
        };
        Ok(Self::new(vec![Mark::Field(Arc::new(field))]).ordered(-10))
    }
}

impl FieldLayer {
    /// Number and value of the heatmap cell that holds a position.
    pub fn value_at(&self, [px, py]: [f64; 2]) -> Option<(usize, f64)> {
        let Content::Cells { x, y, values, .. } = &self.content else {
            return None;
        };
        let cell = |edges: &[f64], v: f64| {
            let ascending = edges[0] <= edges[edges.len() - 1];
            let after = edges.partition_point(|e| if ascending { *e <= v } else { *e >= v });
            (after > 0 && after < edges.len()).then(|| after - 1)
        };
        let index = cell(y, py)? * (x.len() - 1) + cell(x, px)?;
        let value = *values.get(index)?;
        value.is_finite().then_some((index, value))
    }

    pub(crate) fn bounds(&self) -> [f64; 4] {
        self.bounds
    }

    pub(crate) fn colorbar(&self) -> Colorbar {
        Colorbar {
            limits: self.limits,
            steps: self.steps(),
        }
    }

    /// Color bar steps from low to high: start and end as fractions, and color.
    fn steps(&self) -> Vec<([f64; 2], [u8; 4])> {
        let step = |[from, to]: [f64; 2]| {
            let color = opaque(sample(&self.stops, (from + to) / 2.));
            ([from, to], color)
        };
        match &self.content {
            Content::Cells { .. } => ramp_steps(&self.stops),
            Content::Bands(contours) if contours.bands.len() == 1 => vec![step([0., 1.])],
            Content::Bands(contours) => {
                let [low, high] = self.limits;
                let place = |v: f64| (v - low) / (high - low);
                let bands = contours.levels.windows(2);
                bands.map(|p| step([place(p[0]), place(p[1])])).collect()
            }
        }
    }

    pub(crate) fn paint(
        &self,
        target: &mut FrameTarget,
        space: &Space,
    ) -> Result<(), &'static str> {
        let &Space {
            plot,
            scale,
            antialias,
            ..
        } = space;
        match &self.content {
            Content::Cells { x, y, colors, .. } => {
                paint_cells(target, space, [x, y], colors);
            }
            Content::Bands(contours) => {
                for (polygons, (_, color)) in contours.bands.iter().zip(self.steps()) {
                    let mut path = PathBuilder::new();
                    let outline;
                    let polygons = if matches!(target, FrameTarget::Vector(_)) {
                        outline = dissolve(polygons);
                        &outline
                    } else {
                        polygons
                    };
                    for polygon in polygons {
                        let points: Vec<_> =
                            polygon.iter().map(|&[x, y]| space.place(x, y)).collect();
                        push_polygon(&mut path, &points);
                    }
                    let Some(path) = path.finish() else { continue };
                    // Adjacent polygons share edges, so antialiasing would
                    // leave seams between them.
                    target.fill(&path, color, plot, scale, false);
                    if let FrameTarget::Vector(page) = target {
                        page.stroke(path, color, StrokeStyle::new(0.4), Some(plot));
                    }
                }
                for segments in &contours.lines {
                    let mut path = PathBuilder::new();
                    for segment in segments {
                        let [a, b] = segment.map(|[x, y]| space.place(x, y).map(|v| v as f32));
                        path.move_to(a[0], a[1]);
                        path.line_to(b[0], b[1]);
                    }
                    if let Some(path) = path.finish() {
                        target.stroke_pen(path, &Pen::new(LINE, 1.0), plot, scale, antialias);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Outlines of the union of edge-to-edge polygons with one orientation. Sides
/// that two polygons share cancel, so vector files hold only the band's edge.
fn dissolve(polygons: &[Vec<[f64; 2]>]) -> Vec<Vec<[f64; 2]>> {
    type Key = [u64; 2];
    let key = |p: [f64; 2]| -> Key { p.map(|v| (v + 0.).to_bits()) };
    let mut open: HashMap<(Key, Key), u32> = HashMap::new();
    let mut order = Vec::new();
    for polygon in polygons {
        for (i, &a) in polygon.iter().enumerate() {
            let b = polygon[(i + 1) % polygon.len()];
            let (from, to) = (key(a), key(b));
            if from == to {
                continue;
            }
            if let Some(count) = open.get_mut(&(to, from)).filter(|count| **count > 0) {
                *count -= 1;
            } else {
                *open.entry((from, to)).or_default() += 1;
                order.push((from, to));
            }
        }
    }
    let mut next: HashMap<Key, Vec<Key>> = HashMap::new();
    order.retain(|side| match open.get_mut(side) {
        Some(count) if *count > 0 => {
            *count -= 1;
            next.entry(side.0).or_default().push(side.1);
            true
        }
        _ => false,
    });
    let point = |k: Key| k.map(f64::from_bits);
    let mut outlines = Vec::new();
    for (start, _) in order {
        let mut ring: Vec<[f64; 2]> = Vec::new();
        let mut at = start;
        while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
            let a = point(at);
            // Drop the middle of three points on one grid line.
            if let [.., p, q] = ring[..] {
                if (0..2).any(|i| p[i] == q[i] && q[i] == a[i]) {
                    ring.pop();
                }
            }
            ring.push(a);
            at = to;
            if at == start {
                break;
            }
        }
        if ring.len() >= 3 {
            outlines.push(ring);
        }
    }
    outlines
}

fn paint_cells(
    target: &mut FrameTarget,
    space: &Space,
    [x, y]: [&[f64]; 2],
    colors: &[Option<[u8; 3]>],
) {
    let &Space {
        plot,
        domain,
        geometry,
        scale,
        ..
    } = space;
    let columns = x.len() - 1;
    // Edges below a logarithmic axis reach its edge.
    let [x, y] = [(0, x), (1, y)].map(|(axis, edges)| {
        let edges = edges.iter().map(|v| space.scales[axis].transform(*v));
        edges.collect::<Vec<_>>()
    });
    let [x, y] = [&x[..], &y[..]];
    let corner = |column: usize, row: usize| {
        let x = x[column].max(domain[0] - 1e3 * (domain[1] - domain[0]));
        let y = y[row].max(domain[2] - 1e3 * (domain[3] - domain[2]));
        carbonplot_core::paint::mapped(x, y, domain, geometry)
    };
    match target {
        FrameTarget::Raster(image) => {
            let [width, height] = [image.width(), image.height()];
            let range = |low: f32, high: f32, limit: u32| {
                let bound = |v: f32| (v * scale).round().clamp(0., limit as f32) as usize;
                bound(low)..bound(high)
            };
            // Cell under each device pixel center.
            let cell = |edges: &[f64], value: f64| {
                let index = edges.partition_point(|&edge| edge <= value);
                let last = edges.len() - 1;
                (index > 0 && (index <= last || value == edges[last])).then(|| index.min(last) - 1)
            };
            let [left, top, w, h] = geometry;
            let logical = |pixel: usize| (pixel as f64 + 0.5) / f64::from(scale);
            let xs = range(plot.left(), plot.right(), width);
            let lookup: Vec<_> = xs
                .clone()
                .map(|pixel| {
                    let t = (logical(pixel) - left) / w;
                    cell(x, domain[0] + t * (domain[1] - domain[0]))
                })
                .collect();
            let stride = width as usize * 4;
            for pixel_y in range(plot.top(), plot.bottom(), height) {
                let t = 1. - (logical(pixel_y) - top) / h;
                let Some(row) = cell(y, domain[2] + t * (domain[3] - domain[2])) else {
                    continue;
                };
                let start = pixel_y * stride;
                let line = &mut image.data_mut()[start + xs.start * 4..start + xs.end * 4];
                for (pixel, column) in line.as_chunks_mut::<4>().0.iter_mut().zip(&lookup) {
                    if let Some(color) = column.and_then(|c| colors[row * columns + c]) {
                        *pixel = opaque(color);
                    }
                }
            }
        }
        FrameTarget::Vector(page) => {
            for (row, line) in colors.chunks(columns).enumerate() {
                let mut start = 0;
                for run in line.chunk_by(|a, b| a == b) {
                    let end = start + run.len();
                    if let Some(color) = run[0] {
                        let [from, to] = [corner(start, row), corner(end, row + 1)];
                        let [l, r] = [from[0].min(to[0]), from[0].max(to[0])];
                        let [t, b] = [from[1].min(to[1]), from[1].max(to[1])];
                        // Later neighbors cover this overlap, which hides the
                        // seams of antialiasing viewers. Empty cells stay whole.
                        let filled = |cells: Option<&[Option<_>]>| {
                            let whole = cells.is_some_and(|c| c.iter().all(Option::is_some));
                            f32::from(whole && space.is_forward())
                        };
                        let next = filled(line.get(end..=end));
                        let above = (row + 1) * columns;
                        let above = filled(colors.get(above + start..above + end));
                        if let Some(rect) =
                            Rect::from_ltrb(l as f32, t as f32 - above, r as f32 + next, b as f32)
                        {
                            page.fill_clipped(
                                PathBuilder::from_rect(rect),
                                opaque(color),
                                Some(plot),
                            );
                        }
                    }
                    start = end;
                }
            }
        }
    }
}
