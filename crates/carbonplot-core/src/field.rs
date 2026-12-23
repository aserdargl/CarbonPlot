//! Borrowed scalar fields on a rectangular grid: heatmap cells and contours.
use crate::{
    error::{Axis, InputCode},
    Error, Result,
};

/// Row-major samples: `z[row * x.len() + column]` lies at `(x[column], y[row])`.
#[derive(Debug, Clone, Copy)]
pub struct FieldRequest<'a> {
    /// Finite, strictly increasing column centers.
    pub x: &'a [f64],
    /// Finite, strictly increasing row centers.
    pub y: &'a [f64],
    /// NaN and infinite samples are missing.
    pub z: &'a [f64],
}

/// Validated field with cell edges and value range.
#[derive(Debug, Clone)]
pub struct Field<'a> {
    pub request: FieldRequest<'a>,
    /// `x.len() + 1` cell boundaries halfway between centers.
    pub x_edges: Vec<f64>,
    pub y_edges: Vec<f64>,
    /// Smallest and largest finite sample.
    pub range: [f64; 2],
}

/// Filled bands and lines from piecewise-linear interpolation.
#[derive(Debug, Clone, Default)]
pub struct Contours {
    /// Increasing band edges. Band `i` covers `levels[i]..=levels[i + 1]`.
    pub levels: Vec<f64>,
    /// Convex polygons per band.
    pub bands: Vec<Vec<Vec<[f64; 2]>>>,
    /// Line segments for each interior level, `levels[1]` first.
    pub lines: Vec<Vec<[[f64; 2]; 2]>>,
}

fn error(code: InputCode, axis: Option<Axis>, index: Option<usize>) -> Error {
    Error::Input {
        code,
        series: "field".into(),
        axis,
        index,
    }
}

fn edges(centers: &[f64], axis: Axis) -> Result<Vec<f64>> {
    if centers.is_empty() {
        return Err(error(InputCode::Empty, Some(axis), None));
    }
    if let Some(i) = centers.iter().position(|v| !v.is_finite()) {
        return Err(error(InputCode::NonFinite, Some(axis), Some(i)));
    }
    if let Some(i) = centers.windows(2).position(|p| p[0] >= p[1]) {
        return Err(error(InputCode::InvalidSpan, Some(axis), Some(i + 1)));
    }
    let n = centers.len();
    let mut edges = Vec::with_capacity(n + 1);
    if n == 1 {
        edges.extend([centers[0] - 0.5, centers[0] + 0.5]);
    } else {
        edges.push(centers[0] - (centers[1] - centers[0]) / 2.);
        edges.extend(centers.windows(2).map(|p| p[0] + (p[1] - p[0]) / 2.));
        edges.push(centers[n - 1] + (centers[n - 1] - centers[n - 2]) / 2.);
    }
    if !(edges[n] - edges[0]).is_finite() || edges.windows(2).any(|p| p[0] >= p[1]) {
        return Err(error(InputCode::InvalidSpan, Some(axis), None));
    }
    Ok(edges)
}

impl<'a> FieldRequest<'a> {
    pub fn prepare(self) -> Result<Field<'a>> {
        let x_edges = edges(self.x, Axis::X)?;
        let y_edges = edges(self.y, Axis::Y)?;
        if self.x.len().checked_mul(self.y.len()) != Some(self.z.len()) {
            return Err(error(InputCode::LengthMismatch, None, Some(self.z.len())));
        }
        let mut range = [f64::INFINITY, f64::NEG_INFINITY];
        for &v in self.z.iter().filter(|v| v.is_finite()) {
            range = [range[0].min(v), range[1].max(v)];
        }
        if range[0] > range[1] {
            return Err(error(InputCode::Empty, None, None));
        }
        if !(range[1] - range[0]).is_finite() {
            return Err(error(InputCode::InvalidSpan, None, None));
        }
        Ok(Field {
            request: self,
            x_edges,
            y_edges,
            range,
        })
    }
}

type Vertex = [f64; 3];

/// About 2 GB of polygons.
const MOST_PIECES: usize = 16_000_000;

/// Keep the part of a convex polygon where `sign * (z - level) >= 0`.
fn clip(polygon: &[Vertex], level: f64, sign: f64, output: &mut Vec<Vertex>) {
    output.clear();
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let (da, db) = (sign * (a[2] - level), sign * (b[2] - level));
        if da >= 0. {
            output.push(a);
        }
        if (da > 0. && db < 0.) || (da < 0. && db > 0.) {
            output.push(crossing(a, b, level));
        }
    }
}

/// Interpolate in a direction-independent order so shared edges meet exactly.
fn crossing(a: Vertex, b: Vertex, level: f64) -> Vertex {
    let (a, b) = if a[2] <= b[2] { (a, b) } else { (b, a) };
    let t = ((level - a[2]) / (b[2] - a[2])).clamp(0., 1.);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, level]
}

impl Field<'_> {
    /// X minimum, X maximum, Y minimum, Y maximum of the heatmap cells.
    pub fn cell_bounds(&self) -> [f64; 4] {
        [
            self.x_edges[0],
            self.x_edges[self.x_edges.len() - 1],
            self.y_edges[0],
            self.y_edges[self.y_edges.len() - 1],
        ]
    }

    /// X minimum, X maximum, Y minimum, Y maximum of the sample centers.
    pub fn center_bounds(&self) -> [f64; 4] {
        let FieldRequest { x, y, .. } = self.request;
        [x[0], x[x.len() - 1], y[0], y[y.len() - 1]]
    }

    /// Build `bands` equal value bands. Cells with a missing corner stay empty.
    ///
    /// Each cell is split into four triangles around its mean value, which
    /// resolves saddles without a directional bias. A cell inside one band
    /// stays whole.
    pub fn contours(&self, bands: usize) -> Result<Contours> {
        if !(1..=256).contains(&bands) {
            return Err(Error::Axes(
                "Expected between 1 and 256 contour bands".into(),
            ));
        }
        let [low, high] = self.range;
        let bands = if low == high { 1 } else { bands };
        let mut levels: Vec<_> = (0..=bands)
            .map(|i| crate::numeric::lerp(low, high, i as f64 / bands as f64))
            .collect();
        levels[bands] = high;
        self.contours_at(levels)
    }

    /// Build bands between the given increasing `levels`. Values outside them
    /// stay empty, so several fields can share one set of levels.
    pub fn contours_at(&self, levels: Vec<f64>) -> Result<Contours> {
        let FieldRequest { x, y, z } = self.request;
        for (axis, centers) in [(Axis::X, x), (Axis::Y, y)] {
            if centers.len() < 2 {
                return Err(error(InputCode::InvalidSpan, Some(axis), None));
            }
        }
        let flat = self.range[0] == self.range[1] && levels == [self.range[0]; 2];
        if !(2..=257).contains(&levels.len())
            || levels.iter().any(|v| !v.is_finite())
            || !flat && levels.windows(2).any(|p| p[0] >= p[1])
        {
            return Err(Error::Axes(
                "Expected 2 to 257 finite, increasing contour levels".into(),
            ));
        }
        let bands = levels.len() - 1;
        let (lowest, highest) = (levels[0], levels[bands]);
        let mut pieces = 0_usize;
        let band_of = |v: f64| {
            let above = levels.partition_point(|&level| level <= v);
            above.saturating_sub(1).min(bands - 1)
        };
        let mut filled = vec![Vec::new(); bands];
        let mut lines = vec![Vec::new(); bands - 1];
        let (mut lower, mut piece) = (Vec::new(), Vec::new());
        for row in 0..y.len() - 1 {
            for column in 0..x.len() - 1 {
                let corner = |dx: usize, dy: usize| {
                    let index = (row + dy) * x.len() + column + dx;
                    [x[column + dx], y[row + dy], z[index]]
                };
                let corners = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
                if corners.iter().any(|v| !v[2].is_finite()) {
                    continue;
                }
                let center = [
                    x[column] + (x[column + 1] - x[column]) / 2.,
                    y[row] + (y[row + 1] - y[row]) / 2.,
                    corners.iter().map(|v| v[2] / 4.).sum(),
                ];
                let [low, high] = corners
                    .iter()
                    .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], v| {
                        [low.min(v[2]), high.max(v[2])]
                    });
                if high < lowest || low > highest {
                    continue;
                }
                if pieces > MOST_PIECES {
                    return Err(Error::Axes(
                        "The contours need too many polygons. Use fewer levels or a coarser grid"
                            .into(),
                    ));
                }
                let whole = band_of(low);
                if low >= lowest && high <= highest && whole == band_of(high) {
                    filled[whole].push(corners.map(|v| [v[0], v[1]]).to_vec());
                    pieces += 1;
                    continue;
                }
                for side in 0..4 {
                    let triangle = [corners[side], corners[(side + 1) % 4], center];
                    let [a, b, c] = triangle.map(|v| v[2]);
                    let first = band_of(a.min(b).min(c));
                    let last = band_of(a.max(b).max(c));
                    let inside = a.min(b).min(c) >= lowest && a.max(b).max(c) <= highest;
                    pieces += last - first + 1;
                    if first == last && inside {
                        filled[first].push(triangle.map(|v| [v[0], v[1]]).to_vec());
                        continue;
                    }
                    for band in first..=last {
                        clip(&triangle, levels[band], 1., &mut lower);
                        clip(&lower, levels[band + 1], -1., &mut piece);
                        if piece.len() >= 3 {
                            filled[band].push(piece.iter().map(|v| [v[0], v[1]]).collect());
                        }
                    }
                    for level in first + 1..=last {
                        if let Some(segment) = isoline(&triangle, levels[level]) {
                            lines[level - 1].push(segment);
                        }
                    }
                }
            }
        }
        Ok(Contours {
            levels,
            bands: filled,
            lines,
        })
    }
}

/// The half-open vertex test finds zero or two crossed sides.
fn isoline(triangle: &[Vertex; 3], level: f64) -> Option<[[f64; 2]; 2]> {
    let mut ends = (0..3).filter_map(|i| {
        let (a, b) = (triangle[i], triangle[(i + 1) % 3]);
        ((a[2] >= level) != (b[2] >= level)).then(|| {
            let [x, y, _] = crossing(a, b, level);
            [x, y]
        })
    });
    let (a, b) = (ends.next()?, ends.next()?);
    (a != b).then_some([a, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(polygon: &[[f64; 2]]) -> f64 {
        let next = polygon.iter().cycle().skip(1);
        let twice: f64 = polygon
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
            .sum();
        twice / 2.
    }

    #[test]
    fn bands_tile_the_grid_and_lines_follow_a_plane() {
        // z = x, so every band is a vertical strip of equal width.
        let field = FieldRequest {
            x: &[0., 1., 4.],
            y: &[0., 2.],
            z: &[0., 1., 4., 0., 1., 4.],
        }
        .prepare()
        .unwrap();
        assert_eq!(field.x_edges, [-0.5, 0.5, 2.5, 5.5]);
        let contours = field.contours(4).unwrap();
        assert_eq!(contours.levels, [0., 1., 2., 3., 4.]);
        for band in &contours.bands {
            let total: f64 = band.iter().map(|p| area(p)).sum();
            assert!((total - 2.).abs() < 1e-12, "{total}");
        }
        for (index, line) in contours.lines.iter().enumerate() {
            let length: f64 = line.iter().map(|[a, b]| (a[1] - b[1]).abs()).sum();
            assert!((length - 2.).abs() < 1e-12);
            assert!(line
                .iter()
                .flatten()
                .all(|p| (p[0] - (index + 1) as f64).abs() < 1e-12));
        }
    }

    #[test]
    fn shared_levels_leave_values_outside_them_empty() {
        let field = FieldRequest {
            x: &[0., 4.],
            y: &[0., 1.],
            z: &[0., 4., 0., 4.],
        }
        .prepare()
        .unwrap();
        // z = x, so the band from 1 to 3 is two units wide.
        let contours = field.contours_at(vec![1., 3., 9.]).unwrap();
        let total = |band: usize| -> f64 { contours.bands[band].iter().map(|p| area(p)).sum() };
        assert!((total(0) - 2.).abs() < 1e-12 && (total(1) - 1.).abs() < 1e-12);
        assert_eq!(contours.lines.len(), 1);
    }

    #[test]
    fn missing_cells_flat_fields_and_invalid_axes() {
        let request = FieldRequest {
            x: &[0., 1., 2.],
            y: &[0., 1.],
            z: &[1., 1., f64::NAN, 1., 1., 1.],
        };
        let field = request.prepare().unwrap();
        let contours = field.contours(8).unwrap();
        assert_eq!((contours.bands.len(), contours.lines.len()), (1, 0));
        assert_eq!(contours.bands[0].len(), 1);
        assert!(field.contours(0).is_err());
        assert!(field.contours_at(vec![2., 1.]).is_err());
        let codes = [
            FieldRequest {
                x: &[0., 0., 1.],
                ..request
            },
            FieldRequest {
                z: &[1.],
                ..request
            },
            FieldRequest {
                z: &[f64::NAN; 6],
                ..request
            },
        ]
        .map(|request| match request.prepare().unwrap_err() {
            Error::Input { code, .. } => code,
            other => panic!("{other}"),
        });
        assert_eq!(
            codes,
            [
                InputCode::InvalidSpan,
                InputCode::LengthMismatch,
                InputCode::Empty
            ]
        );
    }
}
