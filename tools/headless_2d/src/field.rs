//! Heatmap and contour layers over the shared chart frame.
use crate::chart::{push_polygon, rect_bounds, FrameTarget};
use crate::{Chart, ChartOptions};
use carbonplot_core::{
    field::{Contours, Field},
    paint::mapped,
};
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldStyle {
    /// One flat cell per sample.
    #[default]
    Heatmap,
    /// Filled contours with separating lines and the given number of bands.
    Contour(usize),
}

#[derive(Clone, Debug)]
pub struct FieldOptions {
    pub style: FieldStyle,
    /// Colors from low to high, interpolated in between.
    pub colors: Vec<[u8; 3]>,
    /// Values at the ends of the color scale. Contours always use the data range.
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

enum Content {
    Cells {
        x: Vec<f64>,
        y: Vec<f64>,
        colors: Vec<Option<[u8; 3]>>,
    },
    Bands(Contours),
}

pub(crate) struct FieldLayer {
    content: Content,
    stops: Vec<[u8; 3]>,
    limits: [f64; 2],
}

fn sample(stops: &[[u8; 3]], position: f64) -> [u8; 3] {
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
        if style.colors.is_empty() {
            return Err("Expected at least one color");
        }
        let mut limits = field.range;
        let (bounds, content) = match style.style {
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
                };
                (field.cell_bounds(), cells)
            }
            FieldStyle::Contour(bands) => {
                let contours = field
                    .contours(bands)
                    .map_err(|_| "Contours need a 2 by 2 grid and 1 to 256 bands")?;
                (field.center_bounds(), Content::Bands(contours))
            }
        };
        if limits[0] == limits[1] {
            let padding = limits[0].abs().max(1.) * 0.05;
            limits = [limits[0] - padding, limits[1] + padding];
        }
        let mut chart = Self::frame(bounds, font, options)?;
        chart.field = Some(FieldLayer {
            content,
            stops: style.colors.clone(),
            limits,
        });
        Ok(chart)
    }
}

impl FieldLayer {
    pub(crate) fn limits(&self) -> [f64; 2] {
        self.limits
    }

    fn band_color(&self, index: usize, count: usize) -> [u8; 4] {
        opaque(sample(&self.stops, (index as f64 + 0.5) / count as f64))
    }

    pub(crate) fn paint(
        &self,
        target: &mut FrameTarget,
        plot: Rect,
        domain: [f64; 4],
        scale: f32,
        antialias: bool,
    ) -> Result<(), &'static str> {
        let geometry = rect_bounds(plot);
        match &self.content {
            Content::Cells { x, y, colors } => {
                paint_cells(target, plot, domain, scale, [x, y], colors);
            }
            Content::Bands(contours) => {
                for (index, polygons) in contours.bands.iter().enumerate() {
                    let mut path = PathBuilder::new();
                    for polygon in polygons {
                        let points: Vec<_> = polygon
                            .iter()
                            .map(|&[x, y]| mapped(x, y, domain, geometry))
                            .collect();
                        push_polygon(&mut path, &points);
                    }
                    let Some(path) = path.finish() else { continue };
                    let color = self.band_color(index, contours.bands.len());
                    // Adjacent polygons share edges, so antialiasing would
                    // leave seams between them.
                    target.fill(&path, color, plot, scale, false);
                    if let FrameTarget::Vector(page) = target {
                        page.stroke(path, color, 0.4, None, Some(plot));
                    }
                }
                for segments in &contours.lines {
                    let mut path = PathBuilder::new();
                    for segment in segments {
                        let [a, b] =
                            segment.map(|[x, y]| mapped(x, y, domain, geometry).map(|v| v as f32));
                        path.move_to(a[0], a[1]);
                        path.line_to(b[0], b[1]);
                    }
                    if let Some(path) = path.finish() {
                        target.stroke_path(path, LINE, 1.0, plot, scale, antialias);
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn paint_colorbar(&self, target: &mut FrameTarget, bar: Rect, scale: f32) {
        let count = match &self.content {
            Content::Bands(contours) => contours.bands.len(),
            Content::Cells { .. } => 128,
        };
        let height = bar.height() / count as f32;
        for index in 0..count {
            let top = bar.bottom() - (index + 1) as f32 * height;
            // Overlap the next step to hide seams. Later steps cover it.
            let bottom = (top + 2. * height).min(bar.bottom());
            if let Some(rect) = Rect::from_ltrb(bar.left(), top, bar.right(), bottom) {
                let color = self.band_color(index, count);
                target.fill(&PathBuilder::from_rect(rect), color, bar, scale, false);
            }
        }
    }
}

fn paint_cells(
    target: &mut FrameTarget,
    plot: Rect,
    domain: [f64; 4],
    scale: f32,
    [x, y]: [&[f64]; 2],
    colors: &[Option<[u8; 3]>],
) {
    let geometry = rect_bounds(plot);
    let columns = x.len() - 1;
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
                        let [l, b] = mapped(x[start], y[row], domain, geometry);
                        let [r, t] = mapped(x[end], y[row + 1], domain, geometry);
                        // Later neighbors cover this overlap, which hides the
                        // seams of antialiasing viewers. Empty cells stay whole.
                        let filled = |cells: Option<&[Option<_>]>| {
                            f32::from(cells.is_some_and(|c| c.iter().all(Option::is_some)))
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
