//! Legend placement. Automatic positions avoid the drawn data.
use super::{rect_bounds, Chart, RetainedSeries};
use carbonplot_core::{
    main_plot::{scaled_histogram_bar, SeriesGeometry},
    paint::mapped,
};
use serde::Deserialize;
use tiny_skia::Rect;

const INSET: f64 = 8.0;
/// Clear space wanted between the frame and the data.
const CLEARANCE: f64 = 3.0;

/// Where the legend goes. Charts without named series have none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegendPosition {
    /// The corner or edge center that covers the least data. The upper right wins ties.
    #[default]
    Auto,
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
    /// Beside the plot, which becomes narrower. Never covers data.
    OutsideRight,
    Hidden,
}

/// Left, top, right and bottom in logical pixels.
type Edges = [f64; 4];

struct View {
    domain: [f64; 4],
    geometry: [f64; 4],
}

impl View {
    /// X and Y limits of a pixel frame in display coordinates.
    fn data_edges(&self, [l, t, r, b]: Edges) -> [f64; 4] {
        let [x0, x1, y0, y1] = self.domain;
        let [left, top, width, height] = self.geometry;
        let x = |pixel: f64| x0 + (pixel - left) / width * (x1 - x0);
        let y = |pixel: f64| y1 - (pixel - top) / height * (y1 - y0);
        [x(l), x(r), y(b), y(t)]
    }
}

impl Chart<'_> {
    /// Upper left legend corner for a legend of `size`.
    pub(super) fn legend_origin(&self, plot: Rect, domain: [f64; 4], size: [f32; 2]) -> [f32; 2] {
        let geometry = rect_bounds(plot);
        let [left, top, width, height] = geometry;
        let [w, h] = size.map(f64::from);
        let right = left + width - w - INSET;
        let bottom = top + height - h - INSET;
        let [near, up] = [left + INSET, top + INSET];
        let origin = match self.options.legend_position {
            LegendPosition::TopRight | LegendPosition::Hidden => [right, up],
            LegendPosition::TopLeft => [near, up],
            LegendPosition::BottomRight => [right, bottom],
            LegendPosition::BottomLeft => [near, bottom],
            LegendPosition::OutsideRight => [left + width + INSET, top],
            LegendPosition::Auto => {
                let middle = [left + (width - w) / 2., top + (height - h) / 2.];
                let candidates = [
                    [right, up],
                    [near, up],
                    [right, bottom],
                    [near, bottom],
                    [middle[0], up],
                    [middle[0], bottom],
                    [right, middle[1]],
                    [near, middle[1]],
                ];
                let view = View { domain, geometry };
                let mut best = (f64::INFINITY, candidates[0]);
                for [x, y] in candidates {
                    // A frame larger than the plot fits nowhere else.
                    if x < left || y < top {
                        continue;
                    }
                    let frame = [
                        x - CLEARANCE,
                        y - CLEARANCE,
                        x + w + CLEARANCE,
                        y + h + CLEARANCE,
                    ];
                    let covered = self.covered_area(&view, frame, best.0);
                    if covered < best.0 {
                        best = (covered, [x, y]);
                    }
                    if covered == 0. {
                        break;
                    }
                }
                best.1
            }
        };
        origin.map(|v| v as f32)
    }

    /// Approximate painted area under `frame`. Counting stops at `limit`.
    fn covered_area(&self, view: &View, frame: Edges, limit: f64) -> f64 {
        let mut area = 0.;
        for series in self.series.iter().filter(|series| series.has_samples) {
            self.cover_bars(series, view, frame, &mut area);
            cover_samples(series, view, frame, limit, &mut area);
            for error in &series.errors {
                let end = |v: f64| {
                    let v = v.clamp(view.domain[2 * error.axis], view.domain[2 * error.axis + 1]);
                    let mut point = error.center;
                    point[error.axis] = v;
                    mapped(point[0], point[1], view.domain, view.geometry)
                };
                area += inside_length(end(error.ends[0]), end(error.ends[1]), frame);
            }
            if area >= limit {
                break;
            }
        }
        area
    }

    fn cover_bars(&self, series: &RetainedSeries<'_>, view: &View, frame: Edges, area: &mut f64) {
        let mut add = |sides, y| {
            let Some(bar) = self.bar_rect(sides, y, view.domain, view.geometry) else {
                return;
            };
            let bar = [bar.left(), bar.top(), bar.right(), bar.bottom()].map(f64::from);
            let [w, h] = [0, 1].map(|i| frame[i + 2].min(bar[i + 2]) - frame[i].max(bar[i]));
            if w > 0. && h > 0. {
                *area += w * h;
            }
        };
        match &series.geometry {
            SeriesGeometry::Bar { width } => {
                for (&x, &y) in series.data.x.iter().zip(series.data.y) {
                    if self.scales[0].accepts(x) && self.scales[1].accepts(y) {
                        add([x - width / 2., x + width / 2.], y);
                    }
                }
            }
            SeriesGeometry::Histogram { edges, counts } => {
                for (edge, &count) in edges.windows(2).zip(counts) {
                    if count > 0 {
                        add(scaled_histogram_bar(edge, self.scales[0]), count as f64);
                    }
                }
            }
            _ => {}
        }
    }
}

fn cover_samples(
    series: &RetainedSeries<'_>,
    view: &View,
    frame: Edges,
    limit: f64,
    area: &mut f64,
) {
    let [xs, ys] = series.columns();
    if let SeriesGeometry::Fit { x, y } = &series.geometry {
        cover_line(x, y, series.data.line_width, view, frame, limit, area);
    } else if series.data.show_line {
        let range = visible(xs, series.ordered, view, [frame[0], frame[2]]);
        let (xs, ys) = (&xs[range.clone()], &ys[range]);
        cover_line(xs, ys, series.data.line_width, view, frame, limit, area);
    }
    if let (Some(marker), Some(_)) = (series.data.marker, &series.marker_path) {
        let radius = f64::from(marker.diameter) / 2. + f64::from(marker.outline_margin());
        let [l, t, r, b] = frame;
        let reach = [l - radius, t - radius, r + radius, b + radius];
        let range = visible(xs, series.ordered, view, [reach[0], reach[2]]);
        let [x_low, x_high, y_low, y_high] = view.data_edges(reach);
        for (&x, &y) in xs[range.clone()].iter().zip(&ys[range]) {
            if y < y_low || y > y_high || x < x_low || x > x_high {
                continue;
            }
            let [x, y] = mapped(x, y, view.domain, view.geometry);
            if x > reach[0] && x < reach[2] && y > reach[1] && y < reach[3] {
                *area += 4. * radius * radius;
                if *area >= limit {
                    return;
                }
            }
        }
    }
}

fn cover_line(
    xs: &[f64],
    ys: &[f64],
    width: f32,
    view: &View,
    frame: Edges,
    limit: f64,
    area: &mut f64,
) {
    let width = f64::from(width).max(1.);
    let [x_low, x_high, y_low, y_high] = view.data_edges(frame);
    // Almost all segments of a dense line fail this test, so it runs first.
    // NaN fails no comparison and is rejected after the projection.
    let apart =
        |a: f64, b: f64, low: f64, high: f64| (a < low && b < low) || (a > high && b > high);
    for (x, y) in xs.windows(2).zip(ys.windows(2)) {
        if apart(y[0], y[1], y_low, y_high) || apart(x[0], x[1], x_low, x_high) {
            continue;
        }
        let [from, to] = [0, 1].map(|i| mapped(x[i], y[i], view.domain, view.geometry));
        if from.iter().chain(&to).all(|v| v.is_finite()) {
            *area += width * inside_length(from, to, frame);
            if *area >= limit {
                return;
            }
        }
    }
}

/// Samples that can reach the pixel columns `span`, with one neighbor per side.
fn visible(xs: &[f64], ordered: bool, view: &View, span: [f64; 2]) -> std::ops::Range<usize> {
    if !ordered {
        return 0..xs.len();
    }
    let [from, to, ..] = view.data_edges([span[0], 0., span[1], 0.]);
    let first = xs.partition_point(|&x| x < from).saturating_sub(1);
    let last = xs.partition_point(|&x| x <= to) + 1;
    first..last.min(xs.len())
}

/// Length of the part of segment `a`-`b` that lies inside `frame`.
fn inside_length(a: [f64; 2], b: [f64; 2], frame: Edges) -> f64 {
    let mut span = [0.0_f64, 1.0_f64];
    let delta = [b[0] - a[0], b[1] - a[1]];
    for axis in 0..2 {
        let [low, high] = [frame[axis], frame[axis + 2]];
        if a[axis].max(b[axis]) < low || a[axis].min(b[axis]) > high {
            return 0.;
        }
        if delta[axis] != 0. {
            let ends = [low, high].map(|edge| (edge - a[axis]) / delta[axis]);
            span[0] = span[0].max(ends[0].min(ends[1]));
            span[1] = span[1].min(ends[0].max(ends[1]));
        }
    }
    (span[1] - span[0]).max(0.) * delta[0].hypot(delta[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_measured_inside_the_frame() {
        let frame = [10., 10., 20., 20.];
        assert_eq!(inside_length([0., 15.], [100., 15.], frame), 10.);
        assert_eq!(inside_length([15., 12.], [15., 14.], frame), 2.);
        assert_eq!(inside_length([0., 0.], [9., 9.], frame), 0.);
        // The bounding boxes meet but the segment passes the corner.
        assert_eq!(inside_length([0., 15.], [15., 0.], frame), 0.);
    }

    #[test]
    fn ordered_ranges_keep_segments_that_cross_the_span() {
        let view = View {
            domain: [0., 10., 0., 1.],
            geometry: [0., 0., 100., 100.],
        };
        let xs = [0., 1., 2., 3., 9., 10.];
        assert_eq!(visible(&xs, true, &view, [40., 60.]), 3..5);
        assert_eq!(visible(&xs, true, &view, [95., 200.]), 4..6);
        assert_eq!(visible(&xs, false, &view, [40., 60.]), 0..6);
    }

    #[cfg(windows)]
    mod placement {
        use super::super::*;
        use crate::ChartOptions;
        use carbonplot_core::main_plot::*;

        const SIZE: [f32; 2] = [120., 30.];

        /// Chosen origin and the area covered there and at the upper right.
        fn place(entries: &[SeriesEntry<'_>], config: PlotConfig<'_>) -> ([f32; 2], [f64; 2]) {
            let font = std::fs::read("C:/Windows/Fonts/arial.ttf").unwrap();
            let plot = PlotRequest { config, entries }.prepare().unwrap();
            let mut chart = Chart::from_plot(&plot, &font, &ChartOptions::default()).unwrap();
            let domain = chart.domain(None);
            let (plot, _) = chart.layout(domain).unwrap();
            let view = View {
                domain,
                geometry: rect_bounds(plot),
            };
            let auto = chart.legend_origin(plot, domain, SIZE);
            chart.options.legend_position = LegendPosition::TopRight;
            let corner = chart.legend_origin(plot, domain, SIZE);
            let covered = [auto, corner].map(|[x, y]| {
                let frame = [x, y, x + SIZE[0], y + SIZE[1]].map(f64::from);
                chart.covered_area(&view, frame, f64::INFINITY)
            });
            (auto, covered)
        }

        #[test]
        fn automatic_legend_leaves_every_kind_of_data_uncovered() {
            let x: Vec<_> = (1..=40).map(f64::from).collect();
            let entry = |y| SeriesEntry {
                x: &x,
                y,
                name: "Series",
                ..Default::default()
            };
            for kind in [
                PlotKind::Line,
                PlotKind::Scatter,
                PlotKind::LineMarkers,
                PlotKind::Bar,
                PlotKind::ScatterFit,
            ] {
                for scale in [AxisScale::Linear, AxisScale::Log10] {
                    let config = PlotConfig {
                        kind,
                        scales: [AxisScale::Linear, scale],
                        ..Default::default()
                    };
                    let (_, [auto, corner]) = place(&[entry(&x)], config);
                    assert!(
                        auto == 0. && corner > 0.,
                        "{kind:?} {scale:?} {auto} {corner}"
                    );
                }
            }
            let counts: Vec<_> = (0..200).map(|i| f64::from(i).sqrt()).collect();
            let config = PlotConfig {
                kind: PlotKind::Histogram,
                ..Default::default()
            };
            let (_, [auto, corner]) = place(&[entry(&counts)], config);
            assert!(auto == 0. && corner > 0.);
        }

        #[test]
        fn free_upper_right_is_kept_and_sparse_or_error_marks_count() {
            let entry = |x, y| SeriesEntry {
                x,
                y,
                name: "Series",
                ..Default::default()
            };
            let config = PlotConfig::default();
            // Two samples: only the segment between them crosses the corner.
            let (origin, [auto, corner]) = place(&[entry(&[0., 1.], &[0., 1.])], config);
            assert!(auto == 0. && corner > 0.);
            let (falling, [_, corner]) = place(&[entry(&[0., 1.], &[1., 0.])], config);
            assert!(corner == 0. && falling[0] > origin[0] && falling[1] == origin[1]);
            // A tall error bar reaches the corner although its sample does not.
            let mut errors = entry(&[0., 0.95, 1.], &[0., 0., 0.]);
            errors.y_err = Some(&[f64::NAN, 5., f64::NAN]);
            let (_, [auto, corner]) = place(&[errors], config);
            assert!(auto == 0. && corner > 0.);
        }

        #[test]
        fn dense_data_uses_the_least_covered_spot_and_outside_stays_clear() {
            let font = std::fs::read("C:/Windows/Fonts/arial.ttf").unwrap();
            let x: Vec<_> = (0..20_000).map(|i| f64::from(i) / 100.).collect();
            // Noise fills the plot except for a thinner lower left corner.
            let y: Vec<_> = x
                .iter()
                .enumerate()
                .map(|(i, x)| match (i % 2, *x < 60. && i % 40 != 0) {
                    (0, true) => 0.4,
                    (0, false) => 0.,
                    _ => 1.,
                })
                .collect();
            let options = ChartOptions::default();
            let mut chart = Chart::new(&x, &y, &font, &options).unwrap();
            let domain = chart.domain(None);
            let (plot, _) = chart.layout(domain).unwrap();
            let [left, bottom] = [plot.left(), plot.bottom()];
            let origin = chart.legend_origin(plot, domain, SIZE);
            assert_eq!(origin, [left + 8., bottom - SIZE[1] - 8.]);

            chart.options.legend_position = LegendPosition::OutsideRight;
            let (narrow, [_, pixels, ..]) = chart.layout(domain).unwrap();
            let rows = chart.legend_rows(pixels);
            let [width, _] = chart.legend_size(&rows, pixels, 384.).unwrap();
            let [x, y] = chart.legend_origin(narrow, domain, [width, 30.]);
            assert!(x > narrow.right() && x + width < 960. && y == narrow.top());
            assert!(narrow.right() < plot.right());

            chart.options.legend_position = LegendPosition::Hidden;
            assert!(chart.legend_rows(pixels).is_empty());
        }
    }
}
