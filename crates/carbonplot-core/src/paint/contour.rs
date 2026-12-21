use super::{
    polyline_outline::point_eq,
    raster_colors::{luminance, sample_rgb},
};

pub struct ContourPalette {
    stops: Vec<[u8; 3]>,
}

impl ContourPalette {
    pub fn new(stops: Vec<[u8; 3]>) -> Self {
        Self { stops }
    }

    pub fn band_colors(&self, count: usize) -> Vec<[u8; 4]> {
        (0..count)
            .map(|index| {
                let [r, g, b] = sample_rgb(&self.stops, (index as f64 + 0.5) / count as f64);
                [r, g, b, 255]
            })
            .collect()
    }

    pub fn contrast(&self, position: f64) -> (bool, bool) {
        let lightness = luminance(sample_rgb(&self.stops, position));
        (lightness > 118., lightness > 105.)
    }

    pub fn light_grid(&self) -> bool {
        let color = self
            .stops
            .get(self.stops.len() / 2)
            .copied()
            .unwrap_or_else(|| sample_rgb(&[], 0.));
        let min = u16::from(*color.iter().min().unwrap());
        let max = u16::from(*color.iter().max().unwrap());
        (min + max).div_ceil(2) < 120
    }

    pub fn knot_color(&self, value: f64, low: f64, high: f64) -> [u8; 3] {
        sample_rgb(
            &self.stops,
            (value - low) / crate::numeric::positive_span(high - low, 1e-9),
        )
    }
}

/// The sampled contour field and original matrix knots share a paint rectangle.
pub struct ContourFrame {
    plot: [f64; 4],
    extent: [[f64; 2]; 2],
    reversed: [bool; 2],
}

pub struct ContourDecorations {
    pub grid: [Vec<f64>; 2],
    pub ticks: [Vec<(usize, f64)>; 2],
    pub colorbar: [f64; 4],
    pub bands: Vec<[f64; 4]>,
    pub edges: Vec<(usize, f64)>,
}

pub type ContourKnot = (usize, usize, [f64; 2]);

fn tick_stride(count: usize, span: f64, pitch: f64, min_ticks: usize) -> usize {
    count
        .div_ceil(((span / pitch) as usize).max(min_ticks))
        .max(1)
}

impl ContourFrame {
    pub fn new(plot: [f64; 4], extent: [[f64; 2]; 2], reversed: [bool; 2]) -> Self {
        Self {
            plot,
            extent,
            reversed,
        }
    }

    fn pixel(&self, axis: usize, fraction: f64) -> f64 {
        let fraction = if self.reversed[axis] {
            1. - fraction
        } else {
            fraction
        };
        self.plot[axis] + fraction * self.plot[axis + 2]
    }

    pub fn target(&self) -> [[f64; 2]; 2] {
        [
            [
                self.pixel(0, self.extent[0][0]),
                self.pixel(1, self.extent[1][0]),
            ],
            [
                self.pixel(0, self.extent[0][1]),
                self.pixel(1, self.extent[1][1]),
            ],
        ]
    }

    pub fn centers(&self, x: &[f64], y: &[f64]) -> (Vec<f64>, Vec<f64>) {
        (
            x.iter().map(|&value| self.pixel(0, value)).collect(),
            y.iter().map(|&value| self.pixel(1, value)).collect(),
        )
    }

    pub fn decorations(
        &self,
        centers: [&[f64]; 2],
        counts: [usize; 2],
        levels: usize,
        edge_count: usize,
    ) -> ContourDecorations {
        let [left, top, width, height] = self.plot;
        let spans = [width, height];
        let pitches = [68., 22.];
        let mut grid = [Vec::new(), Vec::new()];
        let ticks = std::array::from_fn(|axis| {
            let start = self.plot[axis];
            let end = start + spans[axis];
            let stride = tick_stride(counts[axis], spans[axis], pitches[axis], 2);
            centers[axis]
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(index, position)| {
                    if !(start..=end).contains(&position) {
                        return None;
                    }
                    grid[axis].push(position);
                    (index < counts[axis] && index % stride == 0).then_some((index, position))
                })
                .collect()
        });
        let bar_x = left + width + 12.;
        let bottom = top + height;
        let step = height / levels.max(1) as f64;
        let bands = (1..=levels)
            .map(|index| [bar_x, bottom - index as f64 * step, 13., step + 0.5])
            .collect();
        let intervals = edge_count.saturating_sub(1);
        let stride = tick_stride(intervals, height, 28., 3);
        let edges = (0..edge_count)
            .step_by(stride)
            .map(|index| {
                let fraction = index as f64 / intervals.max(1) as f64;
                (index, bottom - fraction * height)
            })
            .collect();
        ContourDecorations {
            grid,
            ticks,
            colorbar: [bar_x, top, 13., height],
            bands,
            edges,
        }
    }

    pub fn knots(
        &self,
        centers: [&[f64]; 2],
        [columns, rows]: [usize; 2],
        record_hits: bool,
    ) -> Option<(bool, Vec<ContourKnot>)> {
        let show_markers = rows.saturating_mul(columns) <= 80;
        if !show_markers && !record_hits {
            return Some((false, Vec::new()));
        }
        let x = centers[0].get(..columns)?;
        let y = centers[1].get(..rows)?;
        if x.iter().chain(y).any(|position| !position.is_finite()) {
            return None;
        }
        let [left, top, width, height] = self.plot;
        let xs: Vec<_> = x
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, position)| (left..=left + width).contains(&position))
            .collect();
        let ys = y
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, position)| (top..=top + height).contains(&position));
        let knots = ys
            .flat_map(|(row, y)| xs.iter().map(move |&(column, x)| (row, column, [x, y])))
            .collect();
        Some((show_markers, knots))
    }

    pub fn project(&self, point: [f64; 2]) -> [f64; 2] {
        std::array::from_fn(|axis| {
            let [low, high] = self.extent[axis];
            self.pixel(axis, low + point[axis] * (high - low))
        })
    }

    /// Project an open iso-line, keeping the painter's consecutive vertex rule.
    pub fn polyline(&self, samples: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
        let mut vertices = Vec::with_capacity(samples.len());
        for &sample in samples {
            let point = self.project(sample);
            // Let the host painter handle coordinates beyond its normal range.
            if !point.iter().all(|value| value.abs() <= 1e100) {
                return None;
            }
            if !vertices
                .last()
                .is_some_and(|&previous| point_eq(previous, point))
            {
                vertices.push(point);
            }
        }
        Some(vertices)
    }

    /// Write one RGBA8888 pixel for every native sample, in screen row order.
    pub fn band_pixels(
        &self,
        [width, height]: [usize; 2],
        bands: &[i64],
        palette: &[[u8; 4]],
    ) -> Option<Vec<u8>> {
        let last_band = palette.len().checked_sub(1)? as i64;
        let bytes = width.checked_mul(height)?.checked_mul(4)?;
        if bytes == 0 {
            return Some(Vec::new());
        }
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(bytes).ok()?;
        for y in 0..height {
            let row = if self.reversed[1] { height - 1 - y } else { y } * width;
            for x in 0..width {
                let column = if self.reversed[0] { width - 1 - x } else { x };
                let band = bands
                    .get(row + column)
                    .copied()
                    .unwrap_or(0)
                    .clamp(0, last_band);
                pixels.extend_from_slice(&palette[band as usize]);
            }
        }
        Some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::{ContourFrame, ContourPalette};

    #[test]
    fn knots_keep_source_indices_order_and_marker_limit() {
        let frame = ContourFrame::new([10., 20., 50., 60.], [[0., 1.]; 2], [false; 2]);
        let inputs = [&[61., 60., 10., 9.][..], &[80., 19., 20.][..]];
        assert_eq!(
            frame.knots(inputs, [4, 3], true),
            Some((
                true,
                vec![
                    (0, 1, [60., 80.]),
                    (0, 2, [10., 80.]),
                    (2, 1, [60., 20.]),
                    (2, 2, [10., 20.])
                ]
            ))
        );
        assert_eq!(
            frame.knots([&[0.; 10], &[0.; 8]], [10, 8], false),
            Some((true, vec![]))
        );
        assert_eq!(
            frame.knots([&[0.; 9], &[0.; 9]], [9, 9], false),
            Some((false, vec![]))
        );
        assert!(frame.knots([&[f64::NAN], &[20.]], [1, 1], true).is_none());
    }

    #[test]
    fn decorations_use_original_index_for_sparse_axis_ticks() {
        let frame = ContourFrame::new([10., 20., 100., 60.], [[0., 1.]; 2], [false; 2]);
        let plan = frame.decorations(
            [&[112., 110., 50., 25., 10.], &[20., 30., 60., 80.]],
            [5, 4],
            2,
            5,
        );
        assert_eq!(
            plan.grid,
            [vec![110., 50., 25., 10.], vec![20., 30., 60., 80.]]
        );
        assert_eq!(plan.ticks, [vec![(3, 25.)], vec![(0, 20.), (2, 60.)]]);
        assert_eq!(plan.colorbar, [122., 20., 13., 60.]);
        assert_eq!(plan.bands, [[122., 50., 13., 30.5], [122., 20., 13., 30.5]]);
        assert_eq!(plan.edges, [(0, 80.), (2, 50.), (4, 20.)]);
    }

    #[test]
    fn iso_lines_keep_separate_vertices_and_the_original_first_point() {
        let frame = ContourFrame::new([0., 0., 1., 1.], [[0., 1.]; 2], [false; 2]);
        assert_eq!(
            frame.polyline(&[[0., 0.], [1e-12, 0.], [2e-12, 0.], [0., 0.]]),
            Some(vec![[0., 0.], [2e-12, 0.], [0., 0.]])
        );
        // A move-only path still has an SVG move command.
        assert_eq!(frame.polyline(&[[1., 1.]; 2]), Some(vec![[1., 1.]]));
        assert_eq!(frame.polyline(&[[0., 0.], [f64::INFINITY, 1.]]), None);
    }

    #[test]
    fn contour_colors_keep_even_rounding_and_distinct_contrast_thresholds() {
        let palette = ContourPalette::new(vec![[10, 11, 12], [20, 21, 22]]);
        assert_eq!(
            palette.band_colors(2),
            [[12, 14, 14, 255], [18, 18, 20, 255]]
        );
        assert_eq!(palette.knot_color(2., 2., 2.), [10, 11, 12]);
        assert_eq!(palette.knot_color(f64::NAN, 0., 1.), [20, 21, 22]);
        let palette = ContourPalette::new(vec![[100; 3], [120; 3]]);
        assert_eq!(palette.contrast(0.), (false, false));
        assert_eq!(palette.contrast(0.5), (false, true));
        assert_eq!(palette.contrast(1.), (true, true));
        assert!(!ContourPalette::new(vec![[0; 3], [1, 100, 238]]).light_grid());
        assert!(ContourPalette::new(vec![[255; 3], [1, 100, 237]]).light_grid());
    }

    #[test]
    fn reversed_band_pixels_keep_all_samples_and_original_indices() {
        let frame = ContourFrame::new(
            [10., 20., 80., 60.],
            [[-0.5, 1.5], [0.25, 0.75]],
            [true, true],
        );
        let palette = [[1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255]];
        let pixels = frame
            .band_pixels([3, 2], &[0, 1, 2, -1, 3], &palette)
            .unwrap();
        assert_eq!(
            pixels,
            [palette[0], palette[2], palette[0], palette[2], palette[1], palette[0]].concat()
        );
        assert_eq!(frame.target(), [[130., 65.], [-30., 35.]]);
        assert_eq!(frame.project([0.75, 0.5]), [10., 50.]);
        assert_eq!(
            frame.centers(&[0.125], &[0.25, 0.75]),
            (vec![80.], vec![65., 35.])
        );
    }
}
